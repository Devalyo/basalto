use std::sync::Arc;

use super::{ApplicationLifecycle, CatalogRepository, StarterLibrary};
use crate::{
    domain::{Catalog, Validate},
    error::AppError,
    infrastructure::starter_pack,
};

pub struct StarterContentService {
    repository: Arc<dyn CatalogRepository>,
    library: Arc<dyn StarterLibrary>,
    lifecycle: Arc<ApplicationLifecycle>,
}

impl StarterContentService {
    pub fn new(
        repository: Arc<dyn CatalogRepository>,
        library: Arc<dyn StarterLibrary>,
        lifecycle: Arc<ApplicationLifecycle>,
    ) -> Self {
        Self {
            repository,
            library,
            lifecycle,
        }
    }

    /// None adds/restores missing effect registrations; the desktop app runs it at
    /// startup so included effects are always in the library. Some creates an
    /// independent editable preset copy as well; templates themselves are never
    /// catalog entries.
    pub fn add(&self, template_id: Option<&str>) -> Result<Catalog, AppError> {
        // An unknown template is refused before anything is locked or written.
        let copy = template_id
            .map(|id| starter_pack().preset_from_template(id))
            .transpose()
            .map_err(AppError::Validation)?;
        let _guard = self.lifecycle.begin()?;
        let mut catalog = self.repository.load()?;
        let expected = self.library.shaders();
        let mut changed = copy.is_some();
        for shader in &expected {
            if let Some(existing) = catalog.shaders.iter_mut().find(|item| item.id == shader.id) {
                if existing == shader {
                    continue;
                }
                // A retuned revision keeps identities, control keys and ranges,
                // so presets stay valid when the registration moves.
                if !self.library.is_earlier_registration(existing) {
                    return Err(AppError::Conflict(format!("included shader {} has a conflicting registration; existing data was preserved", shader.name)));
                }
                *existing = shader.clone();
                changed = true;
            } else {
                catalog.shaders.push(shader.clone());
                changed = true;
            }
        }
        if let Some(mut copy) = copy {
            // The copy keeps the template's name, numbered when it is taken.
            let template_name = copy.name.clone();
            let mut suffix = 2;
            while catalog
                .presets
                .iter()
                .any(|preset| preset.name == copy.name)
            {
                copy.name = format!("{template_name} ({suffix})");
                suffix += 1;
            }
            catalog.presets.push(copy);
        }
        catalog.validate().map_err(AppError::Validation)?;
        self.library.materialize().map_err(AppError::Persistence)?;
        // On save failure, only verified reusable assets may remain. Catalog stays
        // unchanged through its atomic repository save; no destructive rollback.
        if changed {
            self.repository.save(&catalog)?;
        }
        Ok(catalog)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::{
        application::CatalogService,
        domain::{ParameterValue, Preset, PresetEffect, PresetId, ShaderId},
        infrastructure::{EmbeddedStarterLibrary, JsonCatalogRepository, LocalShaderLibrary},
        test_support::{effect, SaveFailingRepository},
    };

    struct Fixture {
        directory: tempfile::TempDir,
        repository: Arc<JsonCatalogRepository>,
        lifecycle: Arc<ApplicationLifecycle>,
        service: StarterContentService,
        catalog_service: CatalogService,
    }

    fn fixture() -> Fixture {
        let directory = tempfile::tempdir().unwrap();
        let repository = Arc::new(JsonCatalogRepository::new(
            directory.path().join("catalog.json"),
        ));
        let lifecycle = Arc::new(ApplicationLifecycle::default());
        let service = StarterContentService::new(
            repository.clone(),
            Arc::new(EmbeddedStarterLibrary::new(directory.path())),
            lifecycle.clone(),
        );
        let catalog_service = CatalogService::new(
            repository.clone(),
            Arc::new(LocalShaderLibrary::new(
                directory.path().join("library/shaders"),
            )),
            lifecycle.clone(),
        );
        Fixture {
            directory,
            repository,
            lifecycle,
            service,
            catalog_service,
        }
    }

    #[test]
    fn adds_effects_idempotently_and_creates_independent_editable_copies() {
        let f = fixture();
        let template = starter_pack()
            .presets
            .iter()
            .find(|template| template.id == "crisp")
            .expect("the crisp template");
        let first = f.service.add(Some("crisp")).unwrap();
        assert_eq!(first.shaders.len(), starter_pack().effects.len());
        assert_eq!(
            first.presets[0]
                .effects
                .iter()
                .map(|effect| effect.shader_id)
                .collect::<Vec<_>>(),
            template.shader_ids
        );
        let mut customized = first.presets[0].clone();
        customized.name = "My look".into();
        customized.effects[0].enabled = false;
        f.catalog_service.save_preset(customized.clone()).unwrap();
        f.service.add(None).unwrap();
        let copied = f.service.add(Some("crisp")).unwrap();
        let copied_again = f.service.add(Some("crisp")).unwrap();
        assert_eq!(copied_again.shaders.len(), starter_pack().effects.len());
        assert_eq!(copied_again.presets.len(), 3);
        assert_eq!(copied_again.presets[0], customized);
        assert_eq!(copied_again.presets[1].name, template.name);
        assert_eq!(
            copied_again.presets[2].name,
            format!("{} (2)", template.name)
        );
        assert_ne!(copied.presets[0].id, copied.presets[1].id);
        assert!(copied.presets[1].effects[0].enabled);
        assert_eq!(f.repository.load().unwrap(), copied_again);
    }

    #[test]
    fn earlier_revision_registrations_move_and_presets_keep_their_values() {
        let f = fixture();
        let pack = starter_pack();
        assert!(pack.revision > 1, "the test needs an earlier revision");
        let starter = f.directory.path().join("library/basalto-starter");
        // Every included effect but the last is registered where an earlier
        // revision kept it, the earlier revisions taking turns. The last one
        // is not registered at all.
        let mut current = EmbeddedStarterLibrary::new(f.directory.path()).shaders();
        let unregistered = current.pop().expect("an included effect");
        let mut catalog = Catalog::default();
        for (mut shader, revision) in current.into_iter().zip((1..pack.revision).cycle()) {
            let file = shader.source_path.file_name().unwrap().to_owned();
            shader.source_path = starter.join(revision.to_string()).join(file);
            catalog.shaders.push(shader);
        }
        // A preset of the user's that overrides a reviewed control of one of them.
        let controlled = pack
            .effects
            .iter()
            .find(|effect| effect.id != unregistered.id && !effect.parameters.is_empty())
            .expect("a registered effect with a reviewed control");
        let control = &controlled.parameters[0];
        catalog.presets.push(Preset {
            id: PresetId::new(),
            name: "Mine".into(),
            effects: vec![PresetEffect {
                parameters: BTreeMap::from([(
                    control.key.clone(),
                    ParameterValue::Number(control.max),
                )]),
                ..effect(controlled.id)
            }],
        });
        f.repository.save(&catalog).unwrap();

        let migrated = f.service.add(None).unwrap();

        // Moved or added: every included effect is registered at the current revision.
        let current = starter.join(pack.revision.to_string());
        assert_eq!(migrated.shaders.len(), pack.effects.len());
        assert!(migrated.shaders.contains(&unregistered));
        assert!(migrated
            .shaders
            .iter()
            .all(|shader| shader.source_path.starts_with(&current)));
        assert_eq!(migrated.presets, catalog.presets);
        assert_eq!(f.repository.load().unwrap(), migrated);
        for revision in 1..pack.revision {
            assert!(
                !starter.join(revision.to_string()).exists(),
                "earlier folders are not recreated"
            );
        }
    }

    #[test]
    fn included_effects_are_hidden_not_deleted_and_missing_ones_are_restored() {
        let f = fixture();
        let catalog = f.service.add(None).unwrap();
        let included = catalog.shaders[0].id;
        assert!(matches!(
            f.catalog_service.delete_shader(included),
            Err(AppError::Conflict(_))
        ));
        f.catalog_service.set_shader_hidden(included, true).unwrap();
        let seeded = f.service.add(None).unwrap();
        assert_eq!(seeded.shaders.len(), starter_pack().effects.len());
        assert_eq!(seeded.hidden_shader_ids, [included]);

        // A registration removed by an earlier version is re-added at startup.
        let mut older = seeded.clone();
        older.shaders.retain(|shader| shader.id != included);
        older.hidden_shader_ids.clear();
        f.repository.save(&older).unwrap();
        assert_eq!(
            f.service.add(None).unwrap().shaders.len(),
            starter_pack().effects.len()
        );
    }

    #[test]
    fn unknown_templates_and_busy_lifecycle_make_no_files() {
        let f = fixture();
        assert!(matches!(
            f.service.add(Some("unknown")),
            Err(AppError::Validation(_))
        ));
        let _guard = f.lifecycle.begin().unwrap();
        assert!(matches!(f.service.add(None), Err(AppError::Conflict(_))));
        assert_eq!(std::fs::read_dir(f.directory.path()).unwrap().count(), 0);
    }

    #[test]
    fn existing_custom_catalog_is_preserved_and_id_conflicts_fail_before_writes() {
        let f = fixture();
        let mut unrelated = EmbeddedStarterLibrary::new(f.directory.path()).shaders()[0].clone();
        unrelated.id = ShaderId::new();
        unrelated.name = "Existing import".into();
        unrelated.source_path = f.directory.path().join("existing.fx");
        let initial = Catalog {
            shaders: vec![unrelated.clone()],
            ..Catalog::default()
        };
        f.repository.save(&initial).unwrap();
        let added = f.service.add(None).unwrap();
        assert_eq!(added.shaders[0], unrelated);
        let mut conflict = added.clone();
        conflict.shaders[1].name = "Unexpected existing identity".into();
        f.repository.save(&conflict).unwrap();
        let source = &conflict.shaders[2].source_path;
        std::fs::remove_file(source).unwrap();
        assert!(matches!(
            f.service.add(Some("natural")),
            Err(AppError::Conflict(_))
        ));
        assert_eq!(f.repository.load().unwrap(), conflict);
        assert!(!source.exists());
    }

    #[test]
    fn included_shader_metadata_cannot_be_edited_through_catalog_service() {
        let f = fixture();
        let before = f.service.add(None).unwrap();
        let mut changed = before.shaders[0].clone();
        changed.name = "Changed".into();
        assert!(matches!(
            f.catalog_service.save_shader(changed),
            Err(AppError::Conflict(_))
        ));
        assert_eq!(f.repository.load().unwrap(), before);
    }

    #[test]
    fn altered_assets_do_not_commit_a_new_preset() {
        let f = fixture();
        let before = f.service.add(None).unwrap();
        std::fs::write(&before.shaders[0].source_path, "modified").unwrap();
        assert!(f.service.add(Some("natural")).is_err());
        assert_eq!(f.repository.load().unwrap(), before);
    }

    #[test]
    fn failed_catalog_save_retains_only_reusable_assets() {
        let f = fixture();
        let service = StarterContentService::new(
            Arc::new(SaveFailingRepository),
            Arc::new(EmbeddedStarterLibrary::new(f.directory.path())),
            f.lifecycle.clone(),
        );
        assert!(service.add(Some("natural")).is_err());
        assert!(!f.repository.path().exists());
        let result = f.service.add(Some("natural")).unwrap();
        assert_eq!(result.shaders.len(), starter_pack().effects.len());
        assert_eq!(result.presets.len(), 1);
    }
}
