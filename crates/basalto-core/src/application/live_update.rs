//! Live updates: a changed preset or assignment is sent to the games that use
//! it by rewriting their generated files. Nothing is launched. A backend that
//! watches its files applies the change to a running game; for any other
//! backend the files are what the game's next launch reads.
use crate::{
    domain::{Catalog, Game, GameId, Preset, PresetId, Validate},
    error::AppError,
};

use super::{
    post_processing_service::no_effects, LiveSkip, LiveUpdateResult, PostProcessingService,
};

/// What rewriting one game's generated files did.
enum FilesRewrite {
    /// Written through a backend that updates a running game: the change shows
    /// at once if the game is running. Reported.
    LiveBackend,
    /// Written for the next launch, or nothing to write. Not reported.
    NotReported,
    /// Left as they were: the game holds changes the user has not saved yet.
    UnsavedInGameChanges,
}

impl PostProcessingService {
    /// Sends `preset_id` to every game it is assigned to (after the preset was saved).
    pub fn apply_live(&self, preset_id: PresetId) -> Result<LiveUpdateResult, AppError> {
        let _guard = self.lifecycle.begin()?;
        let catalog = self.repository.load()?;
        let preset = catalog
            .preset(preset_id)
            .ok_or(AppError::PresetNotFound(preset_id))?;
        Ok(self.update_assigned_games(&catalog, preset, true))
    }

    /// Sends an unsaved edit of an existing preset to the games it is assigned to,
    /// so changes show while editing. Nothing is persisted; `apply_live` sends the
    /// saved preset back when the edit is discarded.
    pub fn apply_preset_draft_live(&self, draft: Preset) -> Result<LiveUpdateResult, AppError> {
        draft.validate().map_err(AppError::Validation)?;
        let _guard = self.lifecycle.begin()?;
        let catalog = self.repository.load()?;
        if catalog.preset(draft.id).is_none() {
            return Err(AppError::PresetNotFound(draft.id));
        }
        if let Some(effect) = draft
            .effects
            .iter()
            .find(|effect| catalog.shader(effect.shader_id).is_none())
        {
            return Err(AppError::ShaderNotFound(effect.shader_id));
        }
        Ok(self.update_assigned_games(&catalog, &draft, false))
    }

    /// Sends a game's assigned preset to it (after the assignment changed). No
    /// assigned preset turns its effects off.
    pub fn apply_game_live(&self, game_id: GameId) -> Result<LiveUpdateResult, AppError> {
        let _guard = self.lifecycle.begin()?;
        let catalog = self.repository.load()?;
        let game = catalog
            .game(game_id)
            .ok_or(AppError::GameNotFound(game_id))?;
        let none = no_effects();
        // Not `assigned_preset`: here a dangling assignment is an error, so the
        // game's effects are not turned off because its preset went missing.
        let preset = match game.assigned_preset_id {
            Some(id) => catalog.preset(id).ok_or(AppError::PresetNotFound(id))?,
            None => &none,
        };
        let mut result = LiveUpdateResult::default();
        self.update_game_live(&catalog, game, preset, true, &mut result);
        Ok(result)
    }

    /// Updates every game `preset` is assigned to, in catalog order. Callers
    /// hold the lifecycle guard.
    fn update_assigned_games(
        &self,
        catalog: &Catalog,
        preset: &Preset,
        saved: bool,
    ) -> LiveUpdateResult {
        let mut result = LiveUpdateResult::default();
        for game in catalog
            .games
            .iter()
            .filter(|game| game.assigned_preset_id == Some(preset.id))
        {
            self.update_game_live(catalog, game, preset, saved, &mut result);
        }
        result
    }

    /// Updates one game and records the outcome in `result`: the game's name
    /// when its running session received the change, or the reason when the
    /// game could not be updated. A failure for this game is only recorded, so
    /// it never stops the update of the other games. Callers hold the lifecycle
    /// guard.
    fn update_game_live(
        &self,
        catalog: &Catalog,
        game: &Game,
        preset: &Preset,
        saved: bool,
        result: &mut LiveUpdateResult,
    ) {
        let skip = |result: &mut LiveUpdateResult, reason: String| {
            result.skipped.push(LiveSkip {
                game: game.name.clone(),
                reason,
            });
        };
        match self.rewrite_game_files(catalog, game, preset, saved) {
            Ok(FilesRewrite::LiveBackend) => result.games.push(game.name.clone()),
            Ok(FilesRewrite::NotReported) => {}
            Ok(FilesRewrite::UnsavedInGameChanges) => skip(
                result,
                "changes made in the game are not saved yet; save or discard them in its Launch panel".into(),
            ),
            Err(error) => skip(result, error.to_string()),
        }
    }

    /// Rewrites the game's generated files. No process is started; for a game
    /// that is not running this is the configuration its next launch would write
    /// anyway. A backend that applies rewrites to a running game gets every
    /// change; any other gets saved changes only (`saved`), so a launch outside
    /// Basalto uses the saved preset.
    fn rewrite_game_files(
        &self,
        catalog: &Catalog,
        game: &Game,
        preset: &Preset,
        saved: bool,
    ) -> Result<FilesRewrite, AppError> {
        let resolved = match self.registry.resolve_for_files(
            &self.context,
            &game.backend_preference,
            game,
            preset,
            &catalog.shaders,
        ) {
            Ok(resolved) => resolved,
            // Automatic selection found no backend for this game, so it has no
            // generated files to rewrite. A chosen backend that is unavailable,
            // missing (for example one no longer included in Basalto) or cannot
            // take the preset is an error, reported with the game.
            Err(AppError::NoCompatibleBackend) => return Ok(FilesRewrite::NotReported),
            Err(error) => return Err(error),
        };
        let backend = resolved.backend;
        // Answered by the inspection that resolved the backend.
        let reaches_running_game = resolved.detection.live_updates;
        if !reaches_running_game {
            if !saved {
                return Ok(FilesRewrite::NotReported);
            }
            // Unlike a running game's overlay state, these changes may be from any
            // earlier session: they are saved or discarded first, never overwritten.
            if self.has_unsaved_in_game_changes(catalog, game, backend)? {
                return Ok(FilesRewrite::UnsavedInGameChanges);
            }
        }

        // The same sequence in both cases: plan, in-game choices, files.
        let mut execution = backend
            .prepare(&self.context, game, preset, &catalog.shaders)
            .map_err(AppError::Backend)?;
        self.offer_in_game(catalog, game, backend, preset, &mut execution)?;
        self.execution_engine
            .publish_files(&execution)
            .map_err(AppError::Execution)?;

        if !reaches_running_game {
            return Ok(FilesRewrite::NotReported);
        }
        // The rewritten configuration wins over changes made in the game's overlay.
        backend
            .clear_in_game_changes(&self.context, game)
            .map_err(AppError::Backend)?;
        Ok(FilesRewrite::LiveBackend)
    }
}

#[cfg(test)]
mod tests {
    use std::{
        path::PathBuf,
        sync::{Arc, Mutex},
    };

    use super::*;
    use crate::{
        application::{
            post_processing_service::tests::{one_game, Harness},
            CatalogRepository, ExecutionEngine,
        },
        domain::{
            BackendPreference, CompatibilityIssue, CompatibilityIssueCode, ExecutionOutcome,
            PostProcessingBackend, PreparedExecution, ShaderId,
        },
        test_support::{context, game, shader, single_effect_catalog, FakeBackend, FakeCall},
    };

    /// A backend that applies rewritten files to a game that is running.
    fn live() -> FakeBackend {
        FakeBackend::new("live").live_updates()
    }

    /// A backend whose files a game reads only when it starts.
    fn at_next_launch() -> FakeBackend {
        FakeBackend::new("at-next-launch")
    }

    /// The presets `backend` was asked to plan for, in order.
    fn planned(backend: &FakeBackend) -> Vec<Preset> {
        backend
            .calls()
            .into_iter()
            .filter_map(|call| match call {
                FakeCall::Prepare { preset, .. } => Some(preset),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_saved_preset_reaches_the_running_game_of_a_backend_with_live_updates() {
        let backend = live();
        let h = one_game(&backend);

        let result = h.service.apply_live(h.preset_id()).unwrap();

        assert_eq!(result.games, ["Running game"]);
        assert_eq!(result.skipped, []);
        assert_eq!(planned(&backend), h.catalog.presets);
        assert_eq!(h.published().len(), 1);
    }

    #[test]
    fn a_saved_preset_is_written_for_the_next_launch_when_the_backend_has_no_live_updates() {
        let backend = at_next_launch();
        let h = one_game(&backend);

        let result = h.service.apply_live(h.preset_id()).unwrap();

        // Written, so a launch outside Basalto reads it too, but no running
        // game received it: the game is in neither list.
        assert_eq!(result, LiveUpdateResult::default());
        assert_eq!(planned(&backend), h.catalog.presets);
        assert_eq!(h.published().len(), 1);
    }

    #[test]
    fn an_unsaved_edit_is_not_written_when_the_backend_has_no_live_updates() {
        let backend = at_next_launch();
        let h = one_game(&backend);

        let result = h.service.apply_preset_draft_live(h.switched_off()).unwrap();

        assert_eq!(result, LiveUpdateResult::default());
        assert_eq!(backend.calls(), []);
        assert!(h.published().is_empty());
    }

    #[test]
    fn an_unsaved_edit_reaches_the_running_game_and_is_not_saved() {
        let backend = live();
        let h = one_game(&backend);
        let draft = h.switched_off();

        let result = h.service.apply_preset_draft_live(draft.clone()).unwrap();

        assert_eq!(result.games, ["Running game"]);
        assert_eq!(planned(&backend), [draft]);
        assert_eq!(h.published().len(), 1);
        assert_eq!(h.repository.load().unwrap(), h.catalog);
    }

    #[test]
    fn a_saved_preset_with_every_effect_disabled_is_sent_to_turn_the_effects_off() {
        let backend = live();
        let h = one_game(&backend);
        let off = h.switched_off();
        h.save(|catalog| catalog.presets[0] = off.clone());

        let result = h.service.apply_live(h.preset_id()).unwrap();

        // A launch would refuse a preset with no enabled effect.
        assert_eq!(result.games, ["Running game"]);
        assert_eq!(planned(&backend), [off]);
        assert_eq!(h.published().len(), 1);
    }

    #[test]
    fn a_changed_assignment_is_sent_to_that_game() {
        let backend = live();
        let h = one_game(&backend);
        let other = Preset {
            id: PresetId::new(),
            name: "Other".into(),
            effects: h.catalog.presets[0].effects.clone(),
        };
        h.save(|catalog| {
            catalog.presets.push(other.clone());
            catalog.games[0].assigned_preset_id = Some(other.id);
        });

        let result = h.service.apply_game_live(h.game_id()).unwrap();

        assert_eq!(result.games, ["Running game"]);
        assert_eq!(planned(&backend), [other]);
    }

    #[test]
    fn a_game_left_without_a_preset_is_sent_no_effects() {
        let backend = live();
        let h = one_game(&backend);
        h.save(|catalog| catalog.games[0].assigned_preset_id = None);

        let result = h.service.apply_game_live(h.game_id()).unwrap();

        assert_eq!(result.games, ["Running game"]);
        let planned = planned(&backend);
        assert_eq!(planned.len(), 1);
        assert_eq!(planned[0].effects, []);
        assert_eq!(h.published().len(), 1);
    }

    #[test]
    fn a_preset_or_a_game_that_is_not_in_the_catalog_is_an_error() {
        let backend = live();
        let h = one_game(&backend);
        let unknown_preset = Preset {
            id: PresetId::new(),
            ..h.catalog.presets[0].clone()
        };

        assert!(matches!(
            h.service.apply_live(unknown_preset.id),
            Err(AppError::PresetNotFound(id)) if id == unknown_preset.id
        ));
        assert!(matches!(
            h.service.apply_preset_draft_live(unknown_preset.clone()),
            Err(AppError::PresetNotFound(id)) if id == unknown_preset.id
        ));
        assert!(matches!(
            h.service.apply_game_live(GameId::new()),
            Err(AppError::GameNotFound(_))
        ));
        assert_eq!(backend.calls(), []);
    }

    #[test]
    fn an_unsaved_edit_that_names_an_unknown_shader_is_an_error() {
        let backend = live();
        let h = one_game(&backend);
        let mut draft = h.catalog.presets[0].clone();
        draft.effects[0].shader_id = ShaderId::new();
        let unknown = draft.effects[0].shader_id;

        assert!(matches!(
            h.service.apply_preset_draft_live(draft),
            Err(AppError::ShaderNotFound(id)) if id == unknown
        ));
        assert_eq!(backend.calls(), []);
    }

    #[test]
    fn a_live_update_replaces_the_changes_made_in_the_running_game() {
        let backend = live();
        let h = one_game(&backend);
        backend.change_in_game(h.game_id(), h.switched_off());
        assert!(h.service.in_game_changes(h.game_id()).unwrap().is_some());

        let result = h.service.apply_live(h.preset_id()).unwrap();

        assert_eq!(result.games, ["Running game"]);
        assert_eq!(h.published().len(), 1);
        // The backend is told to forget them once the files are written.
        assert_eq!(
            backend.calls().last(),
            Some(&FakeCall::ClearInGameChanges(h.game_id()))
        );
        assert_eq!(h.service.in_game_changes(h.game_id()).unwrap(), None);
    }

    /// Without live updates the changes may be from any earlier session, so
    /// they are kept until the user saves or discards them.
    #[test]
    fn changes_made_in_the_game_are_not_overwritten_when_the_backend_has_no_live_updates() {
        let backend = at_next_launch();
        let h = one_game(&backend);
        let changed = h.switched_off();
        backend.change_in_game(h.game_id(), changed.clone());

        let result = h.service.apply_live(h.preset_id()).unwrap();

        assert!(result.games.is_empty());
        assert_eq!(result.skipped.len(), 1);
        assert_eq!(result.skipped[0].game, "Running game");
        assert!(result.skipped[0]
            .reason
            .contains("changes made in the game are not saved yet"));
        assert!(h.published().is_empty());
        let kept = h.service.in_game_changes(h.game_id()).unwrap().unwrap();
        assert_eq!(kept.preset, changed);
    }

    /// A backend that refuses every game, with live updates.
    fn refusing() -> FakeBackend {
        live().issues(vec![CompatibilityIssue::error(
            CompatibilityIssueCode::ExecutionEnvironmentUnsupported,
            "This game cannot be reached.",
        )])
    }

    /// `one_game`, with the game's backend preference set.
    fn one_game_preferring(backend: &FakeBackend, preference: BackendPreference) -> Harness {
        Harness::new(
            single_effect_catalog(
                game("/games/demo").name("Running game").backend(preference),
                shader("/effects/vignette.fx").name("Vignette").build(),
            ),
            context(),
            vec![backend.boxed()],
        )
    }

    #[test]
    fn a_game_whose_chosen_backend_cannot_take_the_preset_is_named_with_the_reason() {
        let backend = refusing();
        let h = one_game_preferring(&backend, BackendPreference::Specific(backend.id()));

        let result = h.service.apply_live(h.preset_id()).unwrap();

        assert!(result.games.is_empty());
        assert_eq!(
            result.skipped,
            [LiveSkip {
                game: "Running game".into(),
                reason: "Fake backend can't run this: This game cannot be reached.".into(),
            }]
        );
        assert!(h.published().is_empty());
        assert_eq!(h.launches(), 0, "nothing is launched");
    }

    /// Such a game has no generated files to rewrite, so there is nothing to
    /// report about it.
    #[test]
    fn a_game_for_which_automatic_selection_finds_no_backend_is_left_out() {
        let backend = refusing();
        let h = one_game_preferring(&backend, BackendPreference::Automatic);

        let result = h.service.apply_live(h.preset_id()).unwrap();

        assert_eq!(result, LiveUpdateResult::default());
        assert!(h.published().is_empty());
    }

    #[test]
    fn live_updates_never_launch() {
        let backend = live();
        let h = one_game(&backend);

        h.service.apply_live(h.preset_id()).unwrap();
        h.service.apply_preset_draft_live(h.switched_off()).unwrap();
        h.service.apply_game_live(h.game_id()).unwrap();

        assert_eq!(h.published().len(), 3);
        assert_eq!(h.launches(), 0, "nothing is launched");
    }

    /// Records publications like `CountingEngine`, except that writing any file
    /// in one directory fails.
    struct FailingInOneDirectory {
        failing: PathBuf,
        published: Mutex<Vec<PreparedExecution>>,
    }

    impl ExecutionEngine for FailingInOneDirectory {
        fn publish_files(&self, execution: &PreparedExecution) -> Result<(), String> {
            let fails = execution
                .generated_files
                .iter()
                .any(|file| file.path.starts_with(&self.failing));
            if fails {
                return Err("disk full".into());
            }
            self.published.lock().unwrap().push(execution.clone());
            Ok(())
        }

        fn execute(&self, _execution: &PreparedExecution) -> Result<ExecutionOutcome, String> {
            unreachable!("live updates never launch")
        }
    }

    #[test]
    fn a_live_update_that_fails_for_one_game_still_updates_the_others() {
        let mut catalog = single_effect_catalog(
            game("/games/demo").name("First game"),
            shader("/effects/vignette.fx").build(),
        );
        let preset_id = catalog.presets[0].id;
        catalog.games.push(
            game("/games/demo")
                .name("Second game")
                .preset(preset_id)
                .build(),
        );
        let (first, second) = (catalog.games[0].id, catalog.games[1].id);
        let failed = [LiveSkip {
            game: "First game".into(),
            reason: "execution failed: disk full".into(),
        }];
        // The first game in catalog order fails. A backend that reaches running
        // games reports the second as updated; one that does not still writes the
        // second game's files for its next launch and reports no game as updated.
        let cases: [(FakeBackend, &[&str]); 2] =
            [(live(), &["Second game"]), (at_next_launch(), &[])];
        for (backend, updated) in cases {
            let h = Harness::new(catalog.clone(), context(), vec![]);
            let engine = Arc::new(FailingInOneDirectory {
                failing: backend.directory(&h.context, first),
                published: Default::default(),
            });
            let service = h.service_with(vec![backend.boxed()], engine.clone());

            let result = service.apply_live(preset_id).unwrap();

            assert_eq!(result.games, updated);
            assert_eq!(result.skipped, failed);
            let published = engine.published.lock().unwrap();
            assert_eq!(published.len(), 1, "only the second game's files");
            assert!(published[0].generated_files[0]
                .path
                .starts_with(backend.directory(&h.context, second)));
            drop(published);
            // The same failure for a single game is a reason, not an error.
            let single = service.apply_game_live(first).unwrap();
            assert!(single.games.is_empty());
            assert_eq!(single.skipped, failed);
        }
    }
}
