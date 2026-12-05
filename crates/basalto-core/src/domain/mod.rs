use std::path::Path;

mod backend;
mod catalog;
mod compatibility;
mod game;
mod id;
mod managed_backend;
mod preset;
mod preview;
mod shader;
mod starter_content;

pub use backend::*;
pub use catalog::*;
pub use compatibility::*;
pub use game::*;
pub use id::*;
pub use managed_backend::*;
pub use preset::*;
pub use preview::*;
pub use shader::*;
pub use starter_content::*;

pub trait Validate {
    fn validate(&self) -> Result<(), String>;
}

// The rules several entities share. `field` names the value in the message.

pub(crate) fn require_name(value: &str, field: &str) -> Result<(), String> {
    if value.trim().is_empty() {
        return Err(format!("{field} cannot be empty"));
    }
    if value.chars().count() > 120 {
        return Err(format!("{field} cannot exceed 120 characters"));
    }
    Ok(())
}

/// A path the catalog stores: absolute, so it means the same wherever Basalto
/// is started from, and on a single line.
pub(crate) fn require_absolute_path(path: &Path, field: &str) -> Result<(), String> {
    if !path.is_absolute() {
        return Err(format!("{field} must be an absolute path"));
    }
    require_single_line(path, field)
}

/// No NUL and no line break: a path is written into generated configuration
/// files and launch plans, one value per line.
pub(crate) fn require_single_line(path: &Path, field: &str) -> Result<(), String> {
    if path.to_string_lossy().contains(['\0', '\n', '\r']) {
        return Err(format!("{field} cannot contain nulls or line breaks"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{game, preset, shader};

    #[test]
    fn a_name_cannot_be_empty_or_blank() {
        assert_eq!(require_name("Demo", "game name"), Ok(()));
        for blank in ["", " ", "\t\n"] {
            let error = require_name(blank, "game name").unwrap_err();
            assert!(error.contains("game name cannot be empty"), "{blank:?}");
        }
    }

    #[test]
    fn a_name_cannot_exceed_120_characters() {
        // Characters, not bytes: each "é" is two bytes.
        assert_eq!(require_name(&"é".repeat(120), "preset name"), Ok(()));
        let error = require_name(&"é".repeat(121), "preset name").unwrap_err();
        assert!(error.contains("preset name cannot exceed 120 characters"));
    }

    /// The rule reaches every entity that has a name.
    #[test]
    fn games_shaders_and_presets_reject_an_invalid_name() {
        let mut game = game("vkcube").build();
        let mut shader = shader("/effects/demo.fx").build();
        let mut preset = preset([shader.id]);
        assert_eq!(game.validate(), Ok(()));
        assert_eq!(shader.validate(), Ok(()));
        assert_eq!(preset.validate(), Ok(()));

        let too_long = "n".repeat(121);
        for (name, reason) in [
            ("", "cannot be empty"),
            (too_long.as_str(), "cannot exceed 120 characters"),
        ] {
            game.name = name.into();
            shader.name = name.into();
            preset.name = name.into();
            assert!(game.validate().unwrap_err().contains(reason), "game");
            assert!(shader.validate().unwrap_err().contains(reason), "shader");
            assert!(preset.validate().unwrap_err().contains(reason), "preset");
        }
    }
}
