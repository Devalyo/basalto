//! In-game changes: what the user changed inside a game (in its backend's
//! overlay) since Basalto wrote the game's configuration. The service reads
//! them back as a preset with a summary, so they can be saved, or discards
//! them.
use crate::{
    domain::{Catalog, Game, GameId, PostProcessingBackend, Preset, PresetEffect},
    error::AppError,
    infrastructure::starter_pack,
};

use super::{
    post_processing_service::no_effects, InGameChanges, PostProcessingService, ResolvedBackend,
};

impl PostProcessingService {
    /// The changes made in the game since its configuration was written, as
    /// the preset to save and one summary line per change. `None` when there
    /// are none, or when no backend's files belong to the game.
    pub fn in_game_changes(&self, game_id: GameId) -> Result<Option<InGameChanges>, AppError> {
        let _guard = self.lifecycle.begin()?;
        let catalog = self.repository.load()?;
        let game = catalog
            .game(game_id)
            .ok_or(AppError::GameNotFound(game_id))?;
        // A dangling assignment reads as no preset.
        let current = catalog.assigned_preset(game);
        let none = no_effects();
        let Some(resolved) = self.files_backend(&catalog, game, current.unwrap_or(&none)) else {
            return Ok(None);
        };
        let changed = resolved
            .backend
            .in_game_changes(
                &self.context,
                game,
                current,
                &catalog.presets,
                &catalog.shaders,
            )
            .map_err(AppError::Backend)?;
        Ok(changed.map(|changed| {
            let before = catalog.preset(changed.id);
            let mut summary = Vec::new();
            match before {
                // The catalog does not have this preset: the game made a new one.
                None => summary.push("New preset from the effects tried in the game".into()),
                Some(preset) if Some(preset.id) != current.map(|preset| preset.id) => {
                    summary.push(format!(
                        "Preset {} → {}",
                        current.map_or("None", |preset| preset.name.as_str()),
                        preset.name
                    ));
                }
                Some(_) => {}
            }
            summary.extend(describe_changes(
                &catalog,
                before.unwrap_or(&none),
                &changed,
            ));
            InGameChanges {
                summary,
                preset: changed,
            }
        }))
    }

    /// Forgets the changes made in the game; its configuration stays as written.
    pub fn discard_in_game_changes(&self, game_id: GameId) -> Result<(), AppError> {
        let _guard = self.lifecycle.begin()?;
        let catalog = self.repository.load()?;
        let game = catalog
            .game(game_id)
            .ok_or(AppError::GameNotFound(game_id))?;
        // A dangling assignment reads as no preset.
        let preset = catalog.assigned_preset(game);
        let none = no_effects();
        if let Some(resolved) = self.files_backend(&catalog, game, preset.unwrap_or(&none)) {
            resolved
                .backend
                .clear_in_game_changes(&self.context, game)
                .map_err(AppError::Backend)?;
        }
        Ok(())
    }

    /// Whether the game holds changes made in it (in its backend's overlay) that
    /// differ from its assigned preset and were neither saved nor discarded.
    pub(super) fn has_unsaved_in_game_changes(
        &self,
        catalog: &Catalog,
        game: &Game,
        backend: &dyn PostProcessingBackend,
    ) -> Result<bool, AppError> {
        // A dangling assignment reads as no preset.
        let assigned = catalog.assigned_preset(game);
        backend
            .in_game_changes(
                &self.context,
                game,
                assigned,
                &catalog.presets,
                &catalog.shaders,
            )
            .map(|changes| changes.is_some())
            .map_err(AppError::Backend)
    }

    /// The backend whose files the game uses, live or not.
    fn files_backend<'r>(
        &'r self,
        catalog: &Catalog,
        game: &Game,
        preset: &Preset,
    ) -> Option<ResolvedBackend<'r>> {
        self.registry
            .resolve_for_files(
                &self.context,
                &game.backend_preference,
                game,
                preset,
                &catalog.shaders,
            )
            .ok()
    }
}

/// Human-readable differences between two versions of a preset. Effects are
/// matched by shader, in order, so added and removed effects are named.
fn describe_changes(catalog: &Catalog, before: &Preset, after: &Preset) -> Vec<String> {
    let name = |effect: &PresetEffect| {
        catalog
            .shader(effect.shader_id)
            .map_or("Effect".to_owned(), |shader| shader.name.clone())
    };
    let mut lines = Vec::new();
    let mut used = vec![false; before.effects.len()];
    for new in &after.effects {
        let Some(index) = (0..before.effects.len())
            .find(|&i| !used[i] && before.effects[i].shader_id == new.shader_id)
        else {
            lines.push(format!("Added {}", name(new)));
            continue;
        };
        used[index] = true;
        let old = &before.effects[index];
        if old.enabled != new.enabled {
            lines.push(format!(
                "{} {}",
                name(new),
                if new.enabled { "on" } else { "off" }
            ));
        }
        let metadata = starter_pack().effect(new.shader_id);
        for parameter in metadata
            .map(|m| m.parameters.as_slice())
            .unwrap_or_default()
        {
            // As stored: a number that is out of range is still what changed.
            let value = |effect: &PresetEffect| parameter.stored_or_default(&effect.parameters);
            if value(old) != value(new) {
                lines.push(format!(
                    "{} {} → {}",
                    parameter.label,
                    value(old),
                    value(new)
                ));
            }
        }
    }
    for (index, old) in before.effects.iter().enumerate() {
        if !used[index] {
            lines.push(format!("Removed {}", name(old)));
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        application::{post_processing_service::tests::one_game, CatalogRepository},
        domain::PresetId,
        test_support::{FakeBackend, FakeCall},
    };

    // The backend is a fake: a test says which preset the game shows after
    // changes made in it (`change_in_game`). Reading a real overlay's state is
    // tested with the adapter that has one.

    #[test]
    fn a_game_in_which_nothing_was_changed_has_no_changes() {
        let h = one_game(&FakeBackend::new("fake"));

        assert_eq!(h.service.in_game_changes(h.game_id()).unwrap(), None);
    }

    #[test]
    fn an_effect_switched_off_in_the_game_comes_back_as_the_preset_to_save_with_a_summary() {
        let backend = FakeBackend::new("fake");
        let h = one_game(&backend);
        let changed = h.switched_off();
        backend.change_in_game(h.game_id(), changed.clone());

        let changes = h.service.in_game_changes(h.game_id()).unwrap();

        assert_eq!(
            changes,
            Some(InGameChanges {
                preset: changed,
                summary: vec!["Vignette off".into()],
            })
        );
        // Reading them saves nothing.
        assert_eq!(h.repository.load().unwrap(), h.catalog);
    }

    #[test]
    fn effects_tried_in_a_game_without_a_preset_come_back_as_a_new_preset() {
        let backend = FakeBackend::new("fake");
        let h = one_game(&backend);
        h.save(|catalog| catalog.games[0].assigned_preset_id = None);
        // The game shows a preset the catalog does not have: a new one.
        let tried = Preset {
            id: PresetId::new(),
            name: "Tried in game".into(),
            effects: h.catalog.presets[0].effects.clone(),
        };
        backend.change_in_game(h.game_id(), tried.clone());

        let changes = h.service.in_game_changes(h.game_id()).unwrap().unwrap();

        assert_eq!(changes.preset, tried);
        assert_eq!(
            changes.summary.first().map(String::as_str),
            Some("New preset from the effects tried in the game")
        );
    }

    #[test]
    fn a_preset_chosen_in_the_game_comes_back_as_that_preset_named_in_the_summary() {
        let backend = FakeBackend::new("fake");
        let h = one_game(&backend);
        let second = Preset {
            id: PresetId::new(),
            name: "Second".into(),
            effects: h.catalog.presets[0].effects.clone(),
        };
        h.save(|catalog| catalog.presets.push(second.clone()));
        // The game switched to "Second" and removed its effect there.
        let shown = Preset {
            effects: vec![],
            ..second
        };
        backend.change_in_game(h.game_id(), shown.clone());

        let changes = h.service.in_game_changes(h.game_id()).unwrap().unwrap();

        assert_eq!(changes.preset, shown);
        assert_eq!(
            changes.summary,
            ["Preset Demo → Second", "Removed Vignette"]
        );
    }

    #[test]
    fn discarding_forgets_the_changes_and_leaves_the_saved_preset() {
        let backend = FakeBackend::new("fake");
        let h = one_game(&backend);
        backend.change_in_game(h.game_id(), h.switched_off());

        h.service.discard_in_game_changes(h.game_id()).unwrap();

        assert_eq!(backend.calls(), [FakeCall::ClearInGameChanges(h.game_id())]);
        assert_eq!(h.service.in_game_changes(h.game_id()).unwrap(), None);
        assert_eq!(h.repository.load().unwrap(), h.catalog);
    }

    /// The game starts from the written configuration, so a launch would
    /// overwrite them.
    #[test]
    fn changes_made_in_the_game_stop_a_launch_until_they_are_discarded() {
        let backend = FakeBackend::new("fake");
        let h = one_game(&backend);
        backend.change_in_game(h.game_id(), h.switched_off());

        assert!(matches!(
            h.launch(),
            Err(AppError::InGameChangesPending(name)) if name == "Running game"
        ));
        assert_eq!(h.launches(), 0);

        h.service.discard_in_game_changes(h.game_id()).unwrap();
        h.launch().unwrap();
        assert_eq!(h.launches(), 1);
    }

    /// A backend may hold state of an earlier run that is no change (for
    /// example the same effects as the preset). A launch clears it.
    #[test]
    fn a_launch_without_changes_pending_tells_the_backend_to_forget_its_in_game_state() {
        let backend = FakeBackend::new("fake");
        let h = one_game(&backend);

        h.launch().unwrap();

        assert_eq!(h.launches(), 1);
        assert!(backend
            .calls()
            .contains(&FakeCall::ClearInGameChanges(h.game_id())));
    }
}
