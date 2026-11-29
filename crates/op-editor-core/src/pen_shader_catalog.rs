//! A data-only Shader gallery snapshot. Program and example bytes are not
//! bundled. The validated names resolve only to the original static assets.

use std::{collections::BTreeMap, sync::OnceLock};

use jian_ops_schema::style::ShaderUniformValue;
use serde::Deserialize;

pub const ROUTE: &str = "/pkg/assets/pen-shader-catalog-v1.json";
const APP: &str = "https://app.pen.dev/goodies/shader-library";
const MEDIA: &str =
    "https://hctfc8iexhqk0x3o.public.blob.vercel-storage.com/goodies/shader-library";
const MAX_BYTES: usize = 256 * 1024;

#[derive(Debug, Deserialize)]
struct Catalog {
    version: u8,
    families: Vec<Family>,
}

#[derive(Debug, Deserialize)]
pub struct Family {
    pub family: String,
    pub tiles: [Tile; 5],
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tile {
    pub variant: String,
    pub label: String,
    glsl: String,
    example: String,
    still: String,
    video: Option<String>,
    pub example_index: usize,
    pub size: [u32; 2],
    pub effect: bool,
    pub uniforms: BTreeMap<String, ShaderUniformValue>,
    pub has_bitmaps: bool,
}

impl Tile {
    pub fn source_url(&self) -> String {
        format!("{APP}/assets/{}", self.glsl)
    }

    pub fn document_reference(&self) -> String {
        format!("shaders/{}", self.glsl)
    }

    pub fn example_url(&self) -> String {
        format!("{APP}/examples/{}", self.example)
    }

    pub fn still_url(&self) -> String {
        format!("{MEDIA}/images/{}", self.still)
    }

    pub fn video_url(&self) -> Option<String> {
        Some(format!("{MEDIA}/videos/{}", self.video.as_deref()?))
    }
}

/// Web requests this same-origin package asset only when opening the gallery.
/// Native can reach the index even with no network access.
pub fn families() -> Option<&'static [Family]> {
    static LOADED: OnceLock<Option<Catalog>> = OnceLock::new();
    #[cfg(not(target_arch = "wasm32"))]
    let bytes = include_bytes!("../assets/pen-shader-catalog-v1.json");
    #[cfg(target_arch = "wasm32")]
    let bytes = crate::web_assets::installed_bytes(ROUTE)?;
    LOADED
        .get_or_init(|| parse(bytes))
        .as_ref()
        .map(|catalog| catalog.families.as_slice())
}

pub fn request() {
    #[cfg(target_arch = "wasm32")]
    crate::web_assets::request(ROUTE);
}

/// A flat tile ordinal is stable in one version of the published snapshot.
pub fn tile(index: usize) -> Option<(&'static Family, &'static Tile)> {
    let family = families()?.get(index / 5)?;
    Some((family, &family.tiles[index % 5]))
}

pub fn is_still_url(url: &str) -> bool {
    url.strip_prefix(MEDIA)
        .and_then(|path| path.strip_prefix("/images/"))
        .is_some_and(|name| hashed_name(name, ".webp"))
}

fn parse(bytes: &[u8]) -> Option<Catalog> {
    if bytes.len() > MAX_BYTES {
        return None;
    }
    let catalog = serde_json::from_slice::<Catalog>(bytes).ok()?;
    if catalog.version != 1 || !(1..=128).contains(&catalog.families.len()) {
        return None;
    }
    catalog
        .families
        .iter()
        .all(|family| {
            valid_label(&family.family)
                && family.tiles.iter().enumerate().all(|(index, tile)| {
                    tile.example_index == index
                        && tile.size.iter().all(|&extent| (1..=4096).contains(&extent))
                        && valid_label(&tile.variant)
                        && valid_label(&tile.label)
                        && asset_name(&tile.glsl, ".glsl")
                        && asset_name(&tile.example, ".pen.json")
                        && hashed_name(&tile.still, ".webp")
                        && tile
                            .video
                            .as_deref()
                            .is_none_or(|video| hashed_name(video, ".webm"))
                        && tile.uniforms.len() <= 96
                })
        })
        .then_some(catalog)
}

fn valid_label(label: &str) -> bool {
    !label.is_empty() && label.len() <= 128 && !label.chars().any(char::is_control)
}

fn asset_name(name: &str, extension: &str) -> bool {
    name.strip_suffix(extension).is_some_and(|stem| {
        (1..=96).contains(&stem.len())
            && stem
                .bytes()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric())
            && stem
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
    })
}

fn hashed_name(name: &str, extension: &str) -> bool {
    name.strip_suffix(extension).is_some_and(|stem| {
        stem.len() == 20
            && stem
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pen_shader_catalog_matches_the_live_shape_and_the_authored_tube_recipe() {
        let catalog = families().expect("checked snapshot");
        assert_eq!(catalog.len(), 75);
        assert_eq!(catalog[0].family, "ASCII Echo");
        assert_eq!(catalog[1].family, "Aurō Bevel");
        let index = catalog
            .iter()
            .position(|family| family.family == "Tube")
            .unwrap()
            * 5;
        let (_, tube) = tile(index).unwrap();
        assert_eq!(tube.variant, "Real usage scene");
        assert_eq!(tube.uniforms.len(), 15);
        assert_eq!(tube.uniforms["u_loopDur"], ShaderUniformValue::Float(7.32));
        assert_eq!(
            tube.uniforms["u_thickness"],
            ShaderUniformValue::Float(0.452)
        );
        assert_eq!(tube.document_reference(), "shaders/tube.glsl");
        assert_eq!(tile(index + 1).unwrap().1.variant, "Blue wave");
        assert!(is_still_url(&tube.still_url()));
        assert!(tube.video_url().is_some());
    }

    #[test]
    fn pen_shader_catalog_never_accepts_traversal_or_extra_origin_parameters() {
        assert!(!asset_name("../fallback.glsl", ".glsl"));
        assert!(!asset_name("//example.com/a.glsl", ".glsl"));
        assert!(!asset_name("sub%2Ffile.glsl", ".glsl"));
        assert!(!is_still_url(
            "https://example.com/goodies/shader-library/images/1234567890abcdef1234.webp"
        ));
        assert!(!is_still_url(&format!(
            "{MEDIA}/images/1234567890abcdef1234.webp?other=1"
        )));
        assert!(parse(&vec![b' '; MAX_BYTES + 1]).is_none());
    }
}
