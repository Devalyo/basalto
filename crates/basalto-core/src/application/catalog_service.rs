use std::{path::PathBuf, sync::Arc};

use super::{ApplicationLifecycle, CatalogRepository, ShaderLibrary};
use serde::Deserialize;

use crate::{
    domain::{
        Catalog, Game, GameId, Preset, PresetId, Shader, ShaderFormat, ShaderId,
        ShaderRequirements, Validate,
    },
    error::AppError,
    infrastructure::is_starter_shader,
};

pub struct CatalogService {
    repository: Arc<dyn CatalogRepository>,
    shader_library: Arc<dyn ShaderLibrary>,
    lifecycle: Arc<ApplicationLifecycle>,
}

impl CatalogService {
    pub fn new(
        repository: Arc<dyn CatalogRepository>,
        shader_library: Arc<dyn ShaderLibrary>,
        lifecycle: Arc<ApplicationLifecycle>,
    ) -> Self {
        Self {
            repository,
            shader_library,
            lifecycle,
        }
    }

    pub fn catalog(&self) -> Result<Catalog, AppError> {
        let _guard = self.lifecycle.begin()?;
        self.repository.load()
    }

    pub fn save_game(&self, game: Game) -> Result<Catalog, AppError> {
        game.validate().map_err(AppError::Validation)?;
        self.mutate(|catalog| {
            upsert(&mut catalog.games, game, |value| value.id);
            Ok(())
        })
    }

    pub fn save_shader(&self, shader: Shader) -> Result<Catalog, AppError> {
        if is_starter_shader(shader.id) {
            return Err(AppError::Conflict(
                "included shader metadata is fixed; customize an editable preset copy instead"
                    .into(),
            ));
        }
        shader.validate().map_err(AppError::Validation)?;
        self.mutate(|catalog| {
            let existing = catalog
                .shader(shader.id)
                .ok_or(AppError::ShaderNotFound(shader.id))?;
            if existing.source_path != shader.source_path {
                return Err(AppError::Conflict(
                    "a managed shader source cannot be changed; import it as a new shader".into(),
                ));
            }
            upsert(&mut catalog.shaders, shader, |value| value.id);
            Ok(())
        })
    }

    pub fn import_shader(&self, request: ImportShaderRequest) -> Result<Catalog, AppError> {
        let _guard = self.lifecycle.begin()?;
        let mut catalog = self.repository.load()?;
        let id = ShaderId::new();
        let mut shader = Shader {
            id,
            name: request.name,
            source_path: request.source_path,
            format: request.format,
            include_paths: request.include_paths,
            texture_paths: request.texture_paths,
            requirements: request.requirements,
        };
        shader.validate().map_err(AppError::Validation)?;
        let managed_path = self
            .shader_library
            .import_source(id, &shader.source_path)
            .map_err(AppError::Persistence)?;
        shader.source_path = managed_path.clone();
        catalog.shaders.push(shader);
        let result = catalog
            .validate()
            .map_err(AppError::Validation)
            .and_then(|()| self.repository.save(&catalog));
        if let Err(error) = result {
            let _ = self.shader_library.discard_source(id, &managed_path);
            return Err(error);
        }
        Ok(catalog)
    }

    /// Hidden shaders stay registered and usable by presets; only lists and
    /// pickers leave them out.
    pub fn set_shader_hidden(&self, id: ShaderId, hidden: bool) -> Result<Catalog, AppError> {
        self.mutate(|catalog| {
            if catalog.shader(id).is_none() {
                return Err(AppError::ShaderNotFound(id));
            }
            catalog
                .hidden_shader_ids
                .retain(|hidden_id| *hidden_id != id);
            if hidden {
                catalog.hidden_shader_ids.push(id);
            }
            Ok(())
        })
    }

    pub fn save_preset(&self, preset: Preset) -> Result<Catalog, AppError> {
        preset.validate().map_err(AppError::Validation)?;
        self.mutate(|catalog| {
            upsert(&mut catalog.presets, preset, |value| value.id);
            Ok(())
        })
    }

    pub fn delete_game(&self, id: GameId) -> Result<Catalog, AppError> {
        self.mutate(|catalog| {
            if !remove(&mut catalog.games, id, |value| value.id) {
                return Err(AppError::GameNotFound(id));
            }
            Ok(())
        })
    }

    pub fn delete_shader(&self, id: ShaderId) -> Result<Catalog, AppError> {
        let _guard = self.lifecycle.begin()?;
        let mut catalog = self.repository.load()?;
        let shader = catalog
            .shader(id)
            .cloned()
            .ok_or(AppError::ShaderNotFound(id))?;
        if is_starter_shader(id) {
            return Err(AppError::Conflict(
                "included effects are always in the library; hide this one instead".into(),
            ));
        }
        if let Some(preset) = catalog
            .presets
            .iter()
            .find(|preset| preset.effects.iter().any(|effect| effect.shader_id == id))
        {
            return Err(AppError::Conflict(format!(
                "shader is used by preset {}",
                preset.name
            )));
        }
        let _ = remove(&mut catalog.shaders, id, |value| value.id);
        catalog
            .hidden_shader_ids
            .retain(|hidden_id| *hidden_id != id);
        catalog.validate().map_err(AppError::Validation)?;
        self.repository.save(&catalog)?;
        // The library removes only its own copy of the source and refuses any
        // other path, so a shader registered from elsewhere keeps its file.
        let _ = self
            .shader_library
            .discard_source(shader.id, &shader.source_path);
        Ok(catalog)
    }

    pub fn delete_preset(&self, id: PresetId) -> Result<Catalog, AppError> {
        self.mutate(|catalog| {
            if catalog.preset(id).is_none() {
                return Err(AppError::PresetNotFound(id));
            }
            if let Some(game) = catalog
                .games
                .iter()
                .find(|game| game.assigned_preset_id == Some(id))
            {
                return Err(AppError::Conflict(format!(
                    "preset is assigned to game {}",
                    game.name
                )));
            }
            let _ = remove(&mut catalog.presets, id, |value| value.id);
            Ok(())
        })
    }

    fn mutate(
        &self,
        operation: impl FnOnce(&mut Catalog) -> Result<(), AppError>,
    ) -> Result<Catalog, AppError> {
        let _guard = self.lifecycle.begin()?;
        let mut catalog = self.repository.load()?;
        operation(&mut catalog)?;
        catalog.validate().map_err(AppError::Validation)?;
        self.repository.save(&catalog)?;
        Ok(catalog)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportShaderRequest {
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

fn upsert<T, I: PartialEq>(items: &mut Vec<T>, value: T, id: impl Fn(&T) -> I) {
    if let Some(index) = items.iter().position(|item| id(item) == id(&value)) {
        items[index] = value;
    } else {
        items.push(value);
    }
}

fn remove<T, I: PartialEq>(items: &mut Vec<T>, target: I, id: impl Fn(&T) -> I) -> bool {
    let original_len = items.len();
    items.retain(|item| id(item) != target);
    original_len != items.len()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::{
        infrastructure::{JsonCatalogRepository, LocalShaderLibrary},
        test_support::{effect, import_request, SaveFailingRepository},
    };

    fn service(directory: &std::path::Path) -> CatalogService {
        CatalogService::new(
            Arc::new(JsonCatalogRepository::new(directory.join("catalog.json"))),
            Arc::new(LocalShaderLibrary::new(directory.join("library/shaders"))),
            Arc::new(ApplicationLifecycle::default()),
        )
    }

    #[test]
    fn imports_shader_into_managed_library_and_catalog() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("demo.fx");
        fs::write(&source, "technique Demo {}\n").unwrap();
        let service = service(directory.path());

        let catalog = service.import_shader(import_request(source)).unwrap();

        assert_eq!(catalog.shaders.len(), 1);
        assert!(catalog.shaders[0]
            .source_path
            .starts_with(directory.path().join("library/shaders")));
        assert_eq!(
            fs::read_to_string(&catalog.shaders[0].source_path).unwrap(),
            "technique Demo {}\n"
        );
    }

    #[test]
    fn refuses_to_delete_shader_used_by_a_preset() {
        let directory = tempfile::tempdir().unwrap();
        let service = service(directory.path());
        let source = directory.path().join("demo.fx");
        fs::write(&source, "technique Demo {}\n").unwrap();
        let catalog = service.import_shader(import_request(source)).unwrap();
        let shader_id = catalog.shaders[0].id;
        service
            .save_preset(Preset {
                id: PresetId::new(),
                name: "Uses Demo".into(),
                effects: vec![effect(shader_id)],
            })
            .unwrap();

        assert!(matches!(
            service.delete_shader(shader_id),
            Err(AppError::Conflict(_))
        ));
        assert_eq!(service.catalog().unwrap().shaders.len(), 1);
    }

    #[test]
    fn edits_metadata_without_allowing_source_replacement() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("demo.fx");
        fs::write(&source, "technique Demo {}\n").unwrap();
        let service = service(directory.path());
        let catalog = service.import_shader(import_request(source)).unwrap();
        let mut shader = catalog.shaders[0].clone();
        shader.name = "Updated".into();
        let updated = service.save_shader(shader.clone()).unwrap();
        assert_eq!(updated.shaders[0].name, "Updated");

        shader.source_path = "/outside/replacement.fx".into();
        assert!(matches!(
            service.save_shader(shader),
            Err(AppError::Conflict(_))
        ));
    }

    #[test]
    fn deleting_an_unused_shader_removes_its_managed_source() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("demo.fx");
        fs::write(&source, "technique Demo {}\n").unwrap();
        let service = service(directory.path());
        let catalog = service.import_shader(import_request(source)).unwrap();
        let shader = catalog.shaders[0].clone();
        assert!(shader.source_path.is_file());

        let catalog = service.delete_shader(shader.id).unwrap();

        assert!(catalog.shaders.is_empty());
        assert!(!shader.source_path.exists());
    }

    #[test]
    fn hides_and_shows_a_shader_and_forgets_it_on_delete() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("demo.fx");
        fs::write(&source, "technique Demo {}\n").unwrap();
        let service = service(directory.path());
        let id = service
            .import_shader(import_request(source))
            .unwrap()
            .shaders[0]
            .id;

        assert_eq!(
            service
                .set_shader_hidden(id, true)
                .unwrap()
                .hidden_shader_ids,
            [id]
        );
        assert_eq!(
            service
                .set_shader_hidden(id, true)
                .unwrap()
                .hidden_shader_ids,
            [id]
        );
        assert!(service
            .set_shader_hidden(id, false)
            .unwrap()
            .hidden_shader_ids
            .is_empty());
        assert!(matches!(
            service.set_shader_hidden(ShaderId::new(), true),
            Err(AppError::ShaderNotFound(_))
        ));

        service.set_shader_hidden(id, true).unwrap();
        let catalog = service.delete_shader(id).unwrap();
        assert!(catalog.hidden_shader_ids.is_empty());
    }

    #[test]
    fn failed_catalog_save_rolls_back_the_managed_import() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("demo.fx");
        let library_root = directory.path().join("library/shaders");
        fs::write(&source, "technique Demo {}\n").unwrap();
        let service = CatalogService::new(
            Arc::new(SaveFailingRepository),
            Arc::new(LocalShaderLibrary::new(&library_root)),
            Arc::new(ApplicationLifecycle::default()),
        );

        let result = service.import_shader(import_request(source));

        assert!(matches!(result, Err(AppError::Persistence(_))));
        assert_eq!(fs::read_dir(library_root).unwrap().count(), 0);
    }
}
