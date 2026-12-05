use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{
    require_absolute_path, require_name, require_single_line, BackendId, GameId, PresetId, Validate,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub id: GameId,
    pub name: String,
    pub launch_target: LaunchTarget,
    pub execution_environment: ExecutionEnvironment,
    #[serde(default)]
    pub graphics_api: GraphicsApi,
    pub backend_preference: BackendPreference,
    pub assigned_preset_id: Option<PresetId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum GraphicsApi {
    Vulkan,
    OpenGl,
    Direct3d,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum LaunchTarget {
    Command {
        program: PathBuf,
        #[serde(default)]
        arguments: Vec<String>,
        /// Catalogs written before the field was renamed use the snake_case key.
        #[serde(alias = "working_directory")]
        working_directory: Option<PathBuf>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ExecutionEnvironment {
    Native,
    CompatibilityLayer {
        runtime: String,
        prefix: Option<PathBuf>,
    },
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", content = "backendId", rename_all = "camelCase")]
pub enum BackendPreference {
    #[default]
    Automatic,
    Specific(BackendId),
}

/// What the game's launch target starts. `LaunchTarget` has one variant, so
/// these read its fields without a `match` at every use.
impl Game {
    /// The program to start: an absolute path, or a bare command found on the
    /// executable search path.
    pub fn program(&self) -> &Path {
        let LaunchTarget::Command { program, .. } = &self.launch_target;
        program
    }

    pub fn arguments(&self) -> &[String] {
        let LaunchTarget::Command { arguments, .. } = &self.launch_target;
        arguments
    }

    pub fn working_directory(&self) -> Option<&Path> {
        let LaunchTarget::Command {
            working_directory, ..
        } = &self.launch_target;
        working_directory.as_deref()
    }
}

impl Validate for Game {
    fn validate(&self) -> Result<(), String> {
        require_name(&self.name, "game name")?;
        let program = self.program();
        if program.as_os_str().is_empty() {
            return Err("game launch program cannot be empty".into());
        }
        require_single_line(program, "game launch program")?;
        let mut components = program.components();
        let is_bare_command =
            matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none();
        if !program.is_absolute() && !is_bare_command {
            return Err("game launch program must be an absolute path or a bare command".into());
        }
        if let Some(directory) = self.working_directory() {
            require_absolute_path(directory, "game working directory")?;
        }
        if let ExecutionEnvironment::CompatibilityLayer {
            runtime, prefix, ..
        } = &self.execution_environment
        {
            require_name(runtime, "compatibility runtime")?;
            if let Some(prefix) = prefix {
                require_absolute_path(prefix, "compatibility prefix")?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::game;

    #[test]
    fn rejects_an_invalid_backend_id_while_deserializing() {
        let game_json = format!(
            r#"{{
                "id": "{}",
                "name": "Demo",
                "launchTarget": {{ "kind": "command", "program": "demo", "arguments": [], "workingDirectory": null }},
                "executionEnvironment": {{ "kind": "native" }},
                "graphicsApi": "vulkan",
                "backendPreference": {{ "kind": "specific", "backendId": "Not Valid" }},
                "assignedPresetId": null
            }}"#,
            GameId::new()
        );
        let error = serde_json::from_str::<Game>(&game_json).unwrap_err();

        assert!(error.to_string().contains("backend id"), "{error}");
    }

    #[test]
    fn working_directory_uses_the_frontend_key_and_reads_older_catalogs() {
        let game = game("/usr/bin/vkcube")
            .working_directory("/games/demo")
            .build();
        let json = serde_json::to_value(&game).unwrap();
        assert_eq!(json["launchTarget"]["workingDirectory"], "/games/demo");

        for key in ["workingDirectory", "working_directory"] {
            let mut stored = json.clone();
            let target = stored["launchTarget"].as_object_mut().unwrap();
            target.remove("workingDirectory");
            target.insert(key.into(), "/games/demo".into());
            assert_eq!(
                serde_json::from_value::<Game>(stored).unwrap(),
                game,
                "{key}"
            );
        }
    }

    #[test]
    fn accepts_bare_commands_but_rejects_context_dependent_paths() {
        assert_eq!(game("vkcube").build().validate(), Ok(()));
        assert!(game("./vkcube")
            .build()
            .validate()
            .unwrap_err()
            .contains("absolute path"));
        assert!(game("/usr/bin/vkcube")
            .working_directory("relative/work")
            .build()
            .validate()
            .unwrap_err()
            .contains("working directory"));
    }
}
