// Shaderpack support: folder or .zip packs with a JSON manifest (pack.json) driving the
// post-processing/atmosphere uniforms. Minecraft GLSL shaderpacks (shaders/*.fsh/.vsh)
// are detected and reported, but GLSL cannot be executed by the WGSL renderer.

use serde::Deserialize;
use std::fs;

use crate::packfs;

#[derive(Clone, Copy, Debug)]
pub struct PostParams {
    pub bloom: f32,
    pub godrays: f32,
    pub saturation: f32,
    pub contrast: f32,
    pub exposure: f32,
    pub vignette: f32,
    pub grain: f32,
    pub sharpen: f32,
    pub caustics: f32,
    /// -1 = cool blue shift, +1 = warm golden shift
    pub warmth: f32,
    pub wind: f32,
    pub waves: f32,
}

impl Default for PostParams {
    fn default() -> Self {
        Self {
            bloom: 1.0,
            godrays: 1.0,
            saturation: 1.14,
            contrast: 1.05,
            exposure: 1.0,
            vignette: 1.0,
            grain: 1.0,
            sharpen: 1.0,
            caustics: 1.0,
            warmth: 0.0,
            wind: 1.0,
            waves: 1.0,
        }
    }
}

impl PostParams {
    fn clamped(self) -> Self {
        Self {
            bloom: self.bloom.clamp(0.0, 2.5),
            godrays: self.godrays.clamp(0.0, 2.5),
            saturation: self.saturation.clamp(0.0, 2.5),
            contrast: self.contrast.clamp(0.0, 2.5),
            exposure: self.exposure.clamp(0.2, 3.0),
            vignette: self.vignette.clamp(0.0, 2.0),
            grain: self.grain.clamp(0.0, 3.0),
            sharpen: self.sharpen.clamp(0.0, 3.0),
            caustics: self.caustics.clamp(0.0, 2.5),
            warmth: self.warmth.clamp(-1.0, 1.0),
            wind: self.wind.clamp(0.0, 2.5),
            waves: self.waves.clamp(0.0, 2.5),
        }
    }
}

#[derive(Deserialize, Clone, Default)]
struct PackJson {
    id: Option<String>,
    name: Option<String>,
    description: Option<String>,
    bloom: Option<f32>,
    godrays: Option<f32>,
    saturation: Option<f32>,
    contrast: Option<f32>,
    exposure: Option<f32>,
    vignette: Option<f32>,
    grain: Option<f32>,
    sharpen: Option<f32>,
    caustics: Option<f32>,
    warmth: Option<f32>,
    wind: Option<f32>,
    waves: Option<f32>,
}

#[derive(Clone, Debug)]
pub struct ShaderPack {
    pub id: String,
    pub name: String,
    pub description: String,
    pub params: PostParams,
    /// true when the pack is a Minecraft GLSL shaderpack (detected, not executable)
    pub glsl: bool,
}

pub fn default_dir() -> String {
    std::env::var("MCR_SHADERS_DIR").unwrap_or_else(|_| "shaderpacks".to_string())
}

pub fn base_pack() -> ShaderPack {
    ShaderPack {
        id: "default".into(),
        name: "DEFAULT".into(),
        description: "Built-in renderer look".into(),
        params: PostParams::default(),
        glsl: false,
    }
}

pub fn load_all(dir: &str) -> Vec<ShaderPack> {
    let mut out = vec![base_pack()];
    let Ok(rd) = fs::read_dir(dir) else { return out };
    let mut paths: Vec<_> = rd.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        if name.starts_with('.') || name == "active.txt" || name == "README.md" {
            continue;
        }
        if !path.is_dir() && !(name.ends_with(".zip") || name.ends_with(".jar")) {
            continue;
        }
        let Ok(files) = packfs::read_source(&path) else { continue };
        let pack_json = files
            .iter()
            .find(|(n, _)| n == "pack.json" || (n.ends_with("/pack.json") && n.matches('/').count() <= 1));
        let has_glsl = files.iter().any(|(n, _)| {
            n.starts_with("shaders/")
                && (n.ends_with(".fsh") || n.ends_with(".vsh") || n.ends_with(".glsl") || n == "shaders/shaders.properties")
        });
        let stem = name.trim_end_matches(".zip").trim_end_matches(".jar").to_string();
        let mut pack = ShaderPack {
            id: stem.clone(),
            name: stem.clone(),
            description: String::new(),
            params: PostParams::default(),
            glsl: has_glsl,
        };
        if let Some((_, bytes)) = pack_json {
            let Ok(pj) = serde_json::from_slice::<PackJson>(bytes) else {
                log::warn!("shaderpack '{}': invalid pack.json ignored", name);
                continue;
            };
            if let Some(x) = pj.id {
                pack.id = x;
            }
            if let Some(x) = pj.name {
                pack.name = x;
            }
            if let Some(x) = pj.description {
                pack.description = x;
            }
            let d = PostParams::default();
            pack.params = PostParams {
                bloom: pj.bloom.unwrap_or(d.bloom),
                godrays: pj.godrays.unwrap_or(d.godrays),
                saturation: pj.saturation.unwrap_or(d.saturation),
                contrast: pj.contrast.unwrap_or(d.contrast),
                exposure: pj.exposure.unwrap_or(d.exposure),
                vignette: pj.vignette.unwrap_or(d.vignette),
                grain: pj.grain.unwrap_or(d.grain),
                sharpen: pj.sharpen.unwrap_or(d.sharpen),
                caustics: pj.caustics.unwrap_or(d.caustics),
                warmth: pj.warmth.unwrap_or(d.warmth),
                wind: pj.wind.unwrap_or(d.wind),
                waves: pj.waves.unwrap_or(d.waves),
            }
            .clamped();
        } else if has_glsl {
            pack.name = format!("{} (GLSL)", stem);
            pack.description =
                "Minecraft GLSL shaderpack detected: GLSL cannot run in the WGSL renderer; add pack.json to tune supported effects".into();
        } else {
            continue;
        }
        if out.iter().any(|p| p.id == pack.id) {
            pack.id = format!("{}_{}", pack.id, out.len());
        }
        out.push(pack);
    }
    out
}

pub fn read_active(dir: &str) -> Option<String> {
    if let Ok(v) = std::env::var("MCR_SHADER_PACK") {
        let t = v.trim().to_string();
        if !t.is_empty() {
            return Some(t);
        }
    }
    fs::read_to_string(format!("{}/active.txt", dir))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn save_active(dir: &str, id: &str) {
    let _ = fs::create_dir_all(dir);
    let _ = fs::write(format!("{}/active.txt", dir), format!("{}\n", id));
}

pub fn init(dir: &str) -> (Vec<ShaderPack>, usize, PostParams) {
    let packs = load_all(dir);
    let active = read_active(dir);
    let idx = active
        .and_then(|a| packs.iter().position(|p| p.id == a || p.name.eq_ignore_ascii_case(&a)))
        .unwrap_or(0);
    let params = packs.get(idx).map(|p| p.params).unwrap_or_default();
    (packs, idx, params)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_shaderpack_loads_and_clamps_values() {
        let dir = std::env::temp_dir().join(format!("mcr_shader_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("warm")).unwrap();
        fs::write(
            dir.join("warm/pack.json"),
            r#"{"id":"warm","name":"Warm Pack","saturation":9.0,"warmth":2.0,"bloom":0.5}"#,
        )
        .unwrap();
        fs::create_dir_all(dir.join("glsl_pack/shaders")).unwrap();
        fs::write(dir.join("glsl_pack/shaders/final.fsh"), "void main() {}").unwrap();
        let packs = load_all(dir.to_str().unwrap());
        assert_eq!(packs.len(), 3);
        let warm = packs.iter().find(|p| p.id == "warm").unwrap();
        assert_eq!(warm.name, "Warm Pack");
        assert_eq!(warm.params.saturation, 2.5);
        assert_eq!(warm.params.warmth, 1.0);
        assert_eq!(warm.params.bloom, 0.5);
        let glsl = packs.iter().find(|p| p.id == "glsl_pack").unwrap();
        assert!(glsl.glsl && glsl.name.contains("GLSL"));
        let _ = fs::remove_dir_all(&dir);
    }
}
