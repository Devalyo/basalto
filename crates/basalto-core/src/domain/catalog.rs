use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::{Game, GameId, Preset, PresetId, Shader, ShaderId, Validate};

pub const CURRENT_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub schema_version: u32,
    #[serde(default)]
    pub games: Vec<Game>,
    #[serde(default)]
    pub shaders: Vec<Shader>,
    #[serde(default)]
    pub presets: Vec<Preset>,
    /// Shaders left out of library lists and effect pickers. Presets that
    /// already use one keep working.
    #[serde(default)]
    pub hidden_shader_ids: Vec<ShaderId>,
}

impl Default for Catalog {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            games: Vec::new(),
            shaders: Vec::new(),
            presets: Vec::new(),
            hidden_shader_ids: Vec::new(),
        }
    }
}

/// Lookups by identity. Each returns `None` when the catalog has no such
/// entry; the caller decides whether that is an error.
impl Catalog {
    pub fn game(&self, id: GameId) -> Option<&Game> {
        self.games.iter().find(|game| game.id == id)
    }

    pub fn preset(&self, id: PresetId) -> Option<&Preset> {
        self.presets.iter().find(|preset| preset.id == id)
    }

    pub fn shader(&self, id: ShaderId) -> Option<&Shader> {
        self.shaders.iter().find(|shader| shader.id == id)
    }

    /// The preset assigned to `game`. `None` both when the game has no preset
    /// assigned and when the assigned one is not in the catalog; a caller that
    /// must tell the two apart reads `game.assigned_preset_id` and calls
    /// `preset`. A catalog that passes `validate` has no such dangling
    /// assignment.
    pub fn assigned_preset(&self, game: &Game) -> Option<&Preset> {
        game.assigned_preset_id.and_then(|id| self.preset(id))
    }
}

impl Validate for Catalog {
    fn validate(&self) -> Result<(), String> {
        if self.schema_version != CURRENT_SCHEMA_VERSION {
            return Err(format!(
                "unsupported catalog schema version {}; expected {}",
                self.schema_version, CURRENT_SCHEMA_VERSION
            ));
        }

        for game in &self.games {
            game.validate()?;
        }
        for shader in &self.shaders {
            shader.validate()?;
        }
        for preset in &self.presets {
            preset.validate()?;
        }

        ensure_unique(self.games.iter().map(|game| game.id), "game")?;
        ensure_unique(self.shaders.iter().map(|shader| shader.id), "shader")?;
        ensure_unique(self.presets.iter().map(|preset| preset.id), "preset")?;
        ensure_unique(self.hidden_shader_ids.iter().copied(), "hidden shader")?;

        let shader_ids: HashSet<_> = self.shaders.iter().map(|shader| shader.id).collect();
        if let Some(id) = self
            .hidden_shader_ids
            .iter()
            .find(|id| !shader_ids.contains(id))
        {
            return Err(format!("hidden shader {id} is not in the library"));
        }
        let preset_ids: HashSet<_> = self.presets.iter().map(|preset| preset.id).collect();
        for preset in &self.presets {
            for effect in &preset.effects {
                if !shader_ids.contains(&effect.shader_id) {
                    return Err(format!(
                        "preset {} refers to missing shader {}",
                        preset.name, effect.shader_id
                    ));
                }
            }
        }
        for game in &self.games {
            if let Some(preset_id) = game.assigned_preset_id {
                if !preset_ids.contains(&preset_id) {
                    return Err(format!(
                        "game {} refers to missing preset {}",
                        game.name, preset_id
                    ));
                }
            }
        }
        Ok(())
    }
}

fn ensure_unique<T: Eq + std::hash::Hash + std::fmt::Display + Copy>(
    values: impl Iterator<Item = T>,
    entity: &str,
) -> Result<(), String> {
    let mut seen = HashSet::new();
    for value in values {
        if !seen.insert(value) {
            return Err(format!("duplicate {entity} id {value}"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        domain::{PresetId, ShaderId},
        test_support::{game, preset, shader},
    };

    #[test]
    fn rejects_dangling_shader_reference() {
        let catalog = Catalog {
            presets: vec![preset([ShaderId::new()])],
            ..Catalog::default()
        };
        assert!(catalog.validate().unwrap_err().contains("missing shader"));
    }

    #[test]
    fn rejects_an_unsupported_schema_version() {
        for version in [0, CURRENT_SCHEMA_VERSION + 1] {
            let catalog = Catalog {
                schema_version: version,
                ..Catalog::default()
            };
            let error = catalog.validate().unwrap_err();
            assert!(
                error.contains(&format!("unsupported catalog schema version {version}")),
                "{error}"
            );
        }
    }

    #[test]
    fn rejects_a_duplicate_game_shader_or_preset_id() {
        let shader = shader("/effects/demo.fx").build();
        let preset = preset([shader.id]);
        let game = game("vkcube").build();
        let catalog = Catalog {
            games: vec![game.clone()],
            shaders: vec![shader.clone()],
            presets: vec![preset.clone()],
            ..Catalog::default()
        };
        assert_eq!(catalog.validate(), Ok(()));

        // The same entry a second time, with another name: only the id repeats.
        let mut games = catalog.clone();
        games.games.push(Game {
            name: "Another".into(),
            ..game
        });
        assert!(games.validate().unwrap_err().contains("duplicate game id"));
        let mut shaders = catalog.clone();
        shaders.shaders.push(Shader {
            name: "Another".into(),
            ..shader
        });
        assert!(shaders
            .validate()
            .unwrap_err()
            .contains("duplicate shader id"));
        let mut presets = catalog.clone();
        presets.presets.push(Preset {
            name: "Another".into(),
            ..preset
        });
        assert!(presets
            .validate()
            .unwrap_err()
            .contains("duplicate preset id"));
    }

    #[test]
    fn rejects_a_game_whose_assigned_preset_is_not_in_the_catalog() {
        let missing = PresetId::new();
        let catalog = Catalog {
            games: vec![game("vkcube").name("Orphan").preset(missing).build()],
            ..Catalog::default()
        };

        let error = catalog.validate().unwrap_err();
        assert!(
            error.contains("game Orphan refers to missing preset"),
            "{error}"
        );
        assert!(error.contains(&missing.to_string()), "{error}");
    }

    #[test]
    fn hidden_shaders_must_exist_and_older_catalogs_load_without_the_list() {
        let shader = shader("/effects/Colourfulness.fx").build();
        let mut catalog = Catalog {
            shaders: vec![shader.clone()],
            hidden_shader_ids: vec![ShaderId::new()],
            ..Catalog::default()
        };
        assert!(catalog
            .validate()
            .unwrap_err()
            .contains("not in the library"));
        catalog.hidden_shader_ids = vec![shader.id, shader.id];
        assert!(catalog.validate().unwrap_err().contains("duplicate hidden"));

        let older: Catalog =
            serde_json::from_str(r#"{ "schemaVersion": 1, "shaders": [] }"#).unwrap();
        assert!(older.hidden_shader_ids.is_empty());
    }

    #[test]
    fn accepts_consistent_catalog() {
        let shader = shader("/effects/Colourfulness.fx")
            .name("Colourfulness")
            .build();
        let preset = preset([shader.id]);
        let mut catalog = Catalog {
            games: vec![game("vkcube").name("Vulkan test").preset(preset.id).build()],
            shaders: vec![shader.clone()],
            presets: vec![preset.clone()],
            ..Catalog::default()
        };
        assert_eq!(catalog.validate(), Ok(()));

        // Entries are found by identity, and the game's preset through the game.
        let game = catalog.games[0].clone();
        assert_eq!(catalog.game(game.id), Some(&game));
        assert_eq!(catalog.shader(shader.id), Some(&shader));
        assert_eq!(catalog.preset(preset.id), Some(&preset));
        assert_eq!(catalog.assigned_preset(&game), Some(&preset));
        assert_eq!(catalog.game(GameId::new()), None);
        assert_eq!(catalog.shader(ShaderId::new()), None);
        assert_eq!(catalog.preset(PresetId::new()), None);
        // A dangling assignment reads as no preset, like no assignment at all.
        catalog.presets.clear();
        assert_eq!(catalog.assigned_preset(&game), None);
        assert!(catalog.validate().unwrap_err().contains("missing preset"));
    }
}
