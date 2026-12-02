use std::borrow::Cow;
use std::collections::BTreeMap;

use jian_ops_schema::variable::{VariableDefinition, VariableKind, VariableScalar, VariableValue};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use super::projection::Budget;
use super::{LinkedPenError, LinkedReferenceProblem as Problem, Source};

pub(super) type Theme = BTreeMap<String, String>;

pub(super) struct StyleScope {
    axes: BTreeMap<String, Vec<String>>,
    variables: BTreeMap<String, VariableDefinition>,
}

impl StyleScope {
    pub(super) fn parse(root: &Map<String, Value>) -> Result<Self, LinkedPenError> {
        fn definitions<T: Default + DeserializeOwned>(
            root: &Map<String, Value>,
            field: &str,
        ) -> Result<T, LinkedPenError> {
            root.get(field)
                .filter(|value| !value.is_null())
                .cloned()
                .map(|value| serde_json::from_value(value).map_err(LinkedPenError::Json))
                .transpose()
                .map(Option::unwrap_or_default)
        }
        Ok(Self {
            axes: definitions(root, "themes")?,
            variables: definitions(root, "variables")?,
        })
    }

    pub(super) fn add_defaults(&self, owner: Option<&str>, theme: &mut Theme) {
        for (axis, values) in &self.axes {
            if let Some(first) = values.first() {
                theme.insert(axis_key(owner, axis).into_owned(), first.clone());
            }
        }
    }
}

fn axis_key<'a>(owner: Option<&str>, axis: &'a str) -> Cow<'a, str> {
    match owner {
        Some(alias) => Cow::Owned(format!("{alias}:{axis}")),
        None => Cow::Borrowed(axis),
    }
}

pub(super) fn layer_theme<'a>(
    inherited: &'a Theme,
    owner: Option<&str>,
    value: Option<&Value>,
) -> Result<Cow<'a, Theme>, Problem> {
    let Some(value) = value.filter(|value| !value.is_null()) else {
        return Ok(Cow::Borrowed(inherited));
    };
    let map = value.as_object().ok_or(Problem::InvalidTheme)?;
    let mut theme = Cow::Borrowed(inherited);
    for (axis, value) in map {
        if owner.is_some() && axis.contains(':') {
            return Err(Problem::InvalidTheme);
        }
        let value = value.as_str().ok_or(Problem::InvalidTheme)?;
        theme
            .to_mut()
            .insert(axis_key(owner, axis).into_owned(), value.to_owned());
    }
    Ok(theme)
}

pub(super) struct ScopedStyles<'a, 'bytes> {
    pub(super) sources: &'a BTreeMap<&'a str, Source<'bytes>>,
    pub(super) consumer: &'a StyleScope,
}

impl ScopedStyles<'_, '_> {
    pub(super) fn bind_property(
        &self,
        key: &str,
        value: &Value,
        owner: Option<&str>,
        theme: &Theme,
        budget: &mut Budget,
    ) -> Result<Value, Problem> {
        if matches!(
            key,
            "name" | "role" | "explain" | "metadata" | "context" | "href" | "geometry"
        ) {
            return Ok(value.clone());
        }
        if key == "content" && !value.is_string() && !value.is_null() {
            return Err(Problem::UnsupportedProperty(key.to_owned()));
        }
        if matches!(key, "fill" | "stroke" | "effect" | "effects") && contains_external_paint(value)
        {
            return Err(Problem::UnsupportedProperty(key.to_owned()));
        }
        if !matches!(
            key,
            "fill"
                | "stroke"
                | "effect"
                | "effects"
                | "strokeWidth"
                | "strokeAlignment"
                | "strokeLinecap"
                | "strokeLinejoin"
                | "strokeDash"
                | "cornerRadius"
                | "width"
                | "height"
                | "x"
                | "y"
                | "rotation"
                | "gap"
                | "padding"
                | "opacity"
                | "enabled"
                | "visible"
                | "clip"
                | "clipContent"
                | "flipX"
                | "flipY"
                | "content"
                | "fontFamily"
                | "fontSize"
                | "fontStyle"
                | "fontWeight"
                | "letterSpacing"
                | "lineHeight"
                | "underline"
                | "strikethrough"
        ) {
            // Don't leave an unrecognized source token for the ordinary
            // renderer to resolve accidentally from the consumer palette.
            if contains_token(value) {
                return Err(Problem::UnsupportedProperty(key.to_owned()));
            }
            return Ok(value.clone());
        }
        self.bind_value(value, owner, theme, budget)
    }

    fn bind_value(
        &self,
        value: &Value,
        owner: Option<&str>,
        theme: &Theme,
        budget: &mut Budget,
    ) -> Result<Value, Problem> {
        if let Some(reference) = value.as_str().filter(|s| op_util::is_variable_ref(s)) {
            let scalar = self
                .resolve(reference, owner, theme, 16)
                .ok_or_else(|| Problem::UnresolvedToken(reference.to_owned()))?;
            return Ok(match scalar {
                VariableScalar::Str(value) => {
                    budget.charge(value.len())?;
                    Value::String(value.clone())
                }
                VariableScalar::Num(value) => Value::from(*value),
                VariableScalar::Bool(value) => Value::Bool(*value),
            });
        }
        match value {
            Value::Array(items) => items
                .iter()
                .map(|value| self.bind_value(value, owner, theme, budget))
                .collect::<Result<Vec<_>, _>>()
                .map(Value::Array),
            Value::Object(fields) => fields
                .iter()
                .map(|(key, value)| {
                    Ok((key.clone(), self.bind_value(value, owner, theme, budget)?))
                })
                .collect::<Result<Map<_, _>, _>>()
                .map(Value::Object),
            _ => Ok(value.clone()),
        }
    }

    fn resolve(
        &self,
        reference: &str,
        owner: Option<&str>,
        theme: &Theme,
        remaining: usize,
    ) -> Option<&VariableScalar> {
        if remaining == 0 {
            return None;
        }
        let name = reference.strip_prefix('$')?;
        let (owner, name) = match name.split_once(':') {
            Some((alias, name)) if owner.is_none() && !name.contains(':') => (Some(alias), name),
            Some(_) => return None,
            None => (owner, name),
        };
        let scope = match owner {
            Some(alias) => &self.sources.get(alias)?.styles,
            None => self.consumer,
        };
        let definition = scope.variables.get(name)?;
        let value = match &definition.value {
            VariableValue::Scalar(value) => value,
            // Native Pen chooses the last entry whose own axis predicates
            // match. An unrelated axis (even in this library) cannot disqualify it.
            VariableValue::Themed(values) => {
                &values
                    .iter()
                    .rev()
                    .find(|entry| {
                        entry.theme.as_ref().is_none_or(|entry_theme| {
                            entry_theme.iter().all(|(axis, expected)| {
                                theme.get(axis_key(owner, axis).as_ref()) == Some(expected)
                            })
                        })
                    })?
                    .value
            }
        };
        let value = match value {
            VariableScalar::Str(value) if op_util::is_variable_ref(value) => {
                self.resolve(value, owner, theme, remaining - 1)?
            }
            _ => value,
        };
        match (&definition.kind, value) {
            (VariableKind::Color | VariableKind::String, VariableScalar::Str(_))
            | (VariableKind::Number, VariableScalar::Num(_))
            | (VariableKind::Boolean, VariableScalar::Bool(_)) => Some(value),
            _ => None,
        }
    }
}

fn contains_token(value: &Value) -> bool {
    match value {
        Value::String(value) => op_util::is_variable_ref(value),
        Value::Array(values) => values.iter().any(contains_token),
        Value::Object(fields) => fields.values().any(contains_token),
        _ => false,
    }
}

fn contains_external_paint(value: &Value) -> bool {
    match value {
        Value::Array(values) => values.iter().any(contains_external_paint),
        Value::Object(fields) => {
            matches!(
                fields.get("type").and_then(Value::as_str),
                Some("image" | "video" | "shader")
            ) || fields.values().any(contains_external_paint)
        }
        _ => false,
    }
}
