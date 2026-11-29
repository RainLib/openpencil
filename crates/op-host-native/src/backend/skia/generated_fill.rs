//! Checked child and extent binding for the native Pen ports, separate
//! from the permissive defaults used by ordinary textures and effects.

use super::{runtime_uniforms, NativeBackend};
use skia_safe::runtime_effect::{uniform::Type, ChildPtr, ChildType};
use skia_safe::{Matrix, Shader};

impl NativeBackend {
    pub(in crate::backend) fn build_generated_fill_shader(
        &mut self,
        sksl: &str,
        uniforms: &[(&str, &[f32])],
        children: Vec<(&str, ChildPtr)>,
        extents: &[(&str, [f32; 2])],
        local: &Matrix,
    ) -> Option<Shader> {
        if extents
            .iter()
            .any(|(_, size)| size.iter().any(|v| *v <= 0.0))
        {
            return None;
        }
        self.build_checked_pen_shader(sksl, uniforms, children, extents, local)
    }

    pub(in crate::backend) fn build_checked_pen_shader(
        &mut self,
        sksl: &str,
        uniforms: &[(&str, &[f32])],
        children: Vec<(&str, ChildPtr)>,
        extents: &[(&str, [f32; 2])],
        local: &Matrix,
    ) -> Option<Shader> {
        let effect = self.shader_cache.get_or_compile(sksl)?;
        if effect.children().len() != children.len()
            || effect.children().iter().zip(&children).enumerate().any(
                |(index, (declared, (name, _)))| {
                    declared.index() != index
                        || declared.name() != *name
                        || declared.ty() != ChildType::Shader
                },
            )
        {
            return None;
        }
        for (i, (name, size)) in extents.iter().enumerate() {
            let uniform = effect.find_uniform(name)?;
            if uniform.ty() != Type::Float2
                || uniform.is_array()
                || uniform.is_color()
                || uniform.size_in_bytes() != std::mem::size_of_val(size)
                || uniform.offset().checked_add(uniform.size_in_bytes())? > effect.uniform_size()
                || size.iter().any(|v| !v.is_finite() || *v < 0.0)
                || extents[..i].iter().any(|(existing, _)| existing == name)
            {
                return None;
            }
        }
        let bound: Vec<_> = uniforms
            .iter()
            .copied()
            .filter(|(key, _)| !extents.iter().any(|(name, _)| key == name))
            .chain(extents.iter().map(|(name, size)| (*name, size.as_slice())))
            .collect();
        let data = runtime_uniforms::pack(&effect, &bound);
        let ordered: Vec<_> = children.into_iter().map(|(_, shader)| shader).collect();
        effect.make_shader(data, &ordered, local)
    }
}
