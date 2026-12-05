use std::{collections::HashSet, path::PathBuf};

use serde::{Deserialize, Serialize};

use super::{require_absolute_path, require_name, ShaderId, Validate};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Shader {
    pub id: ShaderId,
    pub name: String,
    pub source_path: PathBuf,
    pub format: ShaderFormat,
    #[serde(default)]
    pub include_paths: Vec<PathBuf>,
    #[serde(default)]
    pub texture_paths: Vec<PathBuf>,
    #[serde(default)]
    pub requirements: ShaderRequirements,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ShaderFormat {
    ReshadeFx,
    GlslFragment,
    LutCube,
    LutPng,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ShaderRequirements {
    #[serde(default)]
    pub external_textures: bool,
    #[serde(default)]
    pub depth_buffer: bool,
    #[serde(default)]
    pub runtime_parameters: bool,
}

impl Validate for Shader {
    fn validate(&self) -> Result<(), String> {
        require_name(&self.name, "shader name")?;
        if self.source_path.as_os_str().is_empty() {
            return Err("shader source path cannot be empty".into());
        }
        require_absolute_path(&self.source_path, "shader source path")?;
        validate_dependency_paths(&self.include_paths, "shader include path")?;
        validate_dependency_paths(&self.texture_paths, "shader texture path")?;
        if self.requirements.external_textures && self.texture_paths.is_empty() {
            return Err(
                "a shader that requires external textures must declare a texture path".into(),
            );
        }
        Ok(())
    }
}

fn validate_dependency_paths(paths: &[PathBuf], label: &str) -> Result<(), String> {
    let mut unique = HashSet::new();
    for path in paths {
        if path.as_os_str().is_empty() {
            return Err(format!("{label} cannot be empty"));
        }
        require_absolute_path(path, label)?;
        if !unique.insert(path) {
            return Err(format!("duplicate {label}: {}", path.display()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shader() -> Shader {
        crate::test_support::shader("/effects/demo.fx").build()
    }

    #[test]
    fn external_textures_require_a_texture_directory() {
        let mut shader = shader();
        shader.requirements.external_textures = true;

        assert!(shader.validate().unwrap_err().contains("texture path"));

        shader.texture_paths.push("/effects/Textures".into());
        assert_eq!(shader.validate(), Ok(()));
    }

    #[test]
    fn rejects_duplicate_or_multiline_dependency_paths() {
        let mut shader = shader();
        shader.include_paths = vec!["/effects/Shaders".into(), "/effects/Shaders".into()];
        assert!(shader.validate().unwrap_err().contains("duplicate"));

        shader.include_paths = vec!["/effects\nInjected".into()];
        assert!(shader.validate().unwrap_err().contains("line breaks"));

        shader.include_paths = vec!["relative/includes".into()];
        assert!(shader.validate().unwrap_err().contains("absolute"));
    }
}
