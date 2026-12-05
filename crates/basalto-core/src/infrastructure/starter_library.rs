use std::{
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use sha2::{Digest, Sha256};

use super::fs_guard::{
    check_exact_file, ensure_directory_chain, is_plain_absolute, publish, to_message,
    DirectoryChainError, ExactFile, Placement,
};
use crate::application::StarterLibrary;
use crate::domain::{Shader, ShaderFormat, ShaderId, ShaderRequirements, StarterPack};

/// Only the current revision is embedded. Earlier revisions' files stay on disk
/// untouched; their registrations are recognized and moved here.
const MANIFEST: &str = include_str!("../../assets/starter/v3/manifest.json");
const PROVENANCE: &str = include_str!("../../assets/starter/v3/PROVENANCE.md");
static SOURCES: &[(&str, &[u8])] = &[
    (
        "BasaltoSharpen.fx",
        include_bytes!("../../assets/starter/v3/BasaltoSharpen.fx"),
    ),
    (
        "BasaltoContrast.fx",
        include_bytes!("../../assets/starter/v3/BasaltoContrast.fx"),
    ),
    (
        "BasaltoSaturation.fx",
        include_bytes!("../../assets/starter/v3/BasaltoSaturation.fx"),
    ),
    (
        "BasaltoMonochrome.fx",
        include_bytes!("../../assets/starter/v3/BasaltoMonochrome.fx"),
    ),
    (
        "BasaltoExposure.fx",
        include_bytes!("../../assets/starter/v3/BasaltoExposure.fx"),
    ),
    (
        "BasaltoGamma.fx",
        include_bytes!("../../assets/starter/v3/BasaltoGamma.fx"),
    ),
    (
        "BasaltoLevels.fx",
        include_bytes!("../../assets/starter/v3/BasaltoLevels.fx"),
    ),
    (
        "BasaltoCurves.fx",
        include_bytes!("../../assets/starter/v3/BasaltoCurves.fx"),
    ),
    (
        "BasaltoVibrance.fx",
        include_bytes!("../../assets/starter/v3/BasaltoVibrance.fx"),
    ),
    (
        "BasaltoWhiteBalance.fx",
        include_bytes!("../../assets/starter/v3/BasaltoWhiteBalance.fx"),
    ),
    (
        "BasaltoSepia.fx",
        include_bytes!("../../assets/starter/v3/BasaltoSepia.fx"),
    ),
    (
        "BasaltoVignette.fx",
        include_bytes!("../../assets/starter/v3/BasaltoVignette.fx"),
    ),
    (
        "BasaltoGrain.fx",
        include_bytes!("../../assets/starter/v3/BasaltoGrain.fx"),
    ),
    (
        "BasaltoChromatic.fx",
        include_bytes!("../../assets/starter/v3/BasaltoChromatic.fx"),
    ),
    (
        "BasaltoPosterize.fx",
        include_bytes!("../../assets/starter/v3/BasaltoPosterize.fx"),
    ),
    (
        "BasaltoScanlines.fx",
        include_bytes!("../../assets/starter/v3/BasaltoScanlines.fx"),
    ),
    (
        "BasaltoDetail.fx",
        include_bytes!("../../assets/starter/v3/BasaltoDetail.fx"),
    ),
    (
        "BasaltoProtanAssist.fx",
        include_bytes!("../../assets/starter/v3/BasaltoProtanAssist.fx"),
    ),
    (
        "BasaltoProtanSimulation.fx",
        include_bytes!("../../assets/starter/v3/BasaltoProtanSimulation.fx"),
    ),
    (
        "BasaltoDeutanAssist.fx",
        include_bytes!("../../assets/starter/v3/BasaltoDeutanAssist.fx"),
    ),
    (
        "BasaltoDeutanSimulation.fx",
        include_bytes!("../../assets/starter/v3/BasaltoDeutanSimulation.fx"),
    ),
    (
        "BasaltoTritanAssist.fx",
        include_bytes!("../../assets/starter/v3/BasaltoTritanAssist.fx"),
    ),
    (
        "BasaltoTritanSimulation.fx",
        include_bytes!("../../assets/starter/v3/BasaltoTritanSimulation.fx"),
    ),
];

pub fn starter_pack() -> &'static StarterPack {
    static PACK: OnceLock<StarterPack> = OnceLock::new();
    PACK.get_or_init(|| serde_json::from_str(MANIFEST).expect("tested starter manifest"))
}

pub fn is_starter_shader(id: ShaderId) -> bool {
    starter_pack().effect(id).is_some()
}

/// Trust curated metadata only when the exact standalone packaged source matches.
/// An ID, filename or user-supplied requirement declaration is not evidence.
pub fn verified_starter_effect(
    shader: &Shader,
) -> Result<Option<&'static crate::domain::StarterEffect>, String> {
    let Some(effect) = starter_pack().effect(shader.id) else {
        return Ok(None);
    };
    let (_, bytes) = SOURCES
        .iter()
        .find(|(name, _)| *name == effect.file_name)
        .ok_or("missing embedded source")?;
    if shader.format != ShaderFormat::ReshadeFx
        || !shader.include_paths.is_empty()
        || !shader.texture_paths.is_empty()
    {
        return Err(format!(
            "{} no longer matches its included standalone metadata",
            shader.name
        ));
    }
    if is_earlier_location(&shader.source_path, effect) {
        return Err(format!(
            "{} still points to an earlier included revision. Restart Basalto or use Verify included effects to move it to the current one.",
            shader.name
        ));
    }
    if !verify_existing(&shader.source_path, bytes)? {
        return Err(format!(
            "Included source is missing: {}. Use Verify included effects to restore it.",
            shader.source_path.display()
        ));
    }
    Ok(Some(effect))
}

/// `…/library/basalto-starter/<n>/<file>` for an earlier revision `n` of `effect`.
fn is_earlier_location(path: &Path, effect: &crate::domain::StarterEffect) -> bool {
    let revision = path
        .parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str()?.parse::<u32>().ok());
    path.file_name() == Some(effect.file_name.as_ref())
        && path
            .parent()
            .and_then(Path::parent)
            .is_some_and(|root| root.ends_with("library/basalto-starter"))
        && revision.is_some_and(|revision| (1..effect.resource_revision).contains(&revision))
}

pub struct EmbeddedStarterLibrary {
    application_data: PathBuf,
}

impl EmbeddedStarterLibrary {
    pub fn new(application_data: impl Into<PathBuf>) -> Self {
        Self {
            application_data: application_data.into(),
        }
    }

    fn root(&self, revision: u32) -> PathBuf {
        self.application_data
            .join("library/basalto-starter")
            .join(revision.to_string())
    }

    fn current_root(&self) -> PathBuf {
        self.root(starter_pack().revision)
    }

    /// Where `materialize` puts the manifest of the embedded revision.
    pub fn manifest_path(&self) -> PathBuf {
        self.current_root().join("manifest.json")
    }

    fn files(&self) -> Vec<(PathBuf, &'static [u8])> {
        let root = self.current_root();
        let mut files: Vec<_> = SOURCES
            .iter()
            .map(|(name, bytes)| (root.join(name), *bytes))
            .collect();
        files.push((self.manifest_path(), MANIFEST.as_bytes()));
        files.push((root.join("PROVENANCE.md"), PROVENANCE.as_bytes()));
        files
    }

    fn prepare_directories(&self, revision: &str) -> Result<(), String> {
        if !is_plain_absolute(&self.application_data) {
            return Err(
                "starter library requires an absolute application-data root without traversal"
                    .into(),
            );
        }
        // The application-data root is trusted composition-root configuration.
        fs::create_dir_all(&self.application_data).map_err(to_message)?;
        let relative = Path::new("library/basalto-starter").join(revision);
        ensure_directory_chain(&self.application_data, &relative, true).map_err(|error| match error
        {
            DirectoryChainError::Redirected(path) => format!(
                "starter directory is redirected or not a directory: {}",
                path.display()
            ),
            DirectoryChainError::Io(message) => message,
        })
    }
}

impl StarterLibrary for EmbeddedStarterLibrary {
    fn shaders(&self) -> Vec<Shader> {
        starter_pack()
            .effects
            .iter()
            .map(|effect| Shader {
                id: effect.id,
                name: effect.name.clone(),
                source_path: self.root(effect.resource_revision).join(&effect.file_name),
                format: ShaderFormat::ReshadeFx,
                include_paths: vec![],
                texture_paths: vec![],
                requirements: ShaderRequirements::default(),
            })
            .collect()
    }

    fn is_earlier_registration(&self, shader: &Shader) -> bool {
        let Some(current) = self.shaders().into_iter().find(|item| item.id == shader.id) else {
            return false;
        };
        let effect = starter_pack()
            .effect(shader.id)
            .expect("registration comes from the manifest");
        let moved = Shader {
            source_path: current.source_path.clone(),
            ..shader.clone()
        };
        moved == current
            && (1..effect.resource_revision)
                .any(|revision| shader.source_path == self.root(revision).join(&effect.file_name))
    }

    fn materialize(&self) -> Result<(), String> {
        embedded_sources_verified()?;
        self.prepare_directories(&starter_pack().revision.to_string())?;
        let files = self.files();
        // Inspect every existing file before adding any missing file.
        for (path, bytes) in &files {
            verify_existing(path, bytes)?;
        }
        for (destination, bytes) in files {
            if verify_existing(&destination, bytes)? {
                continue;
            }
            // Same-directory hard link publishes completed bytes atomically and
            // refuses an intervening destination rather than replacing it.
            publish(&destination, bytes, Placement::CreateNew, None)?;
        }
        Ok(())
    }
}

/// Checks the manifest against the compiled payload, not against network input.
/// Embedded bytes cannot change at runtime, so this runs once per process.
fn embedded_sources_verified() -> Result<(), String> {
    static CHECK: OnceLock<Result<(), String>> = OnceLock::new();
    CHECK
        .get_or_init(|| {
            for effect in &starter_pack().effects {
                let (_, bytes) = SOURCES
                    .iter()
                    .find(|(name, _)| *name == effect.file_name)
                    .ok_or_else(|| format!("missing embedded starter effect {}", effect.name))?;
                if format!("{:x}", Sha256::digest(bytes)) != effect.sha256 {
                    return Err(format!(
                        "embedded starter checksum mismatch for {}",
                        effect.name
                    ));
                }
            }
            Ok(())
        })
        .clone()
}

/// Re-reads installed bytes on every call. `Ok(false)` means absent.
fn verify_existing(path: &Path, bytes: &[u8]) -> Result<bool, String> {
    match check_exact_file(path, bytes)? {
        ExactFile::Absent => Ok(false),
        ExactFile::Matches => Ok(true),
        ExactFile::Modified => Err(format!("Included effect file was modified or redirected; preserved, not overwritten: {}. Move or delete it, then choose Verify included effects (About) to restore the original. Nothing else was restored meanwhile.", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Validate;
    use std::collections::HashSet;

    /// The size of the included collection. README.md and
    /// docs/INCLUDED_CONTENT.md quote these two numbers, so this is the one
    /// test that states them; the others read what they need from the manifest.
    #[test]
    fn the_included_collection_has_23_effects_and_7_preset_templates() {
        let pack = starter_pack();
        assert_eq!(pack.effects.len(), 23);
        assert_eq!(pack.presets.len(), 7);
    }

    #[test]
    fn embedded_manifest_and_every_effect_are_consistent() {
        let directory = tempfile::tempdir().unwrap();
        let library = EmbeddedStarterLibrary::new(directory.path());
        let pack = starter_pack();
        let ids: HashSet<_> = pack.effects.iter().map(|effect| effect.id).collect();
        assert_eq!(ids.len(), pack.effects.len());
        for preset in &pack.presets {
            assert!(!preset.shader_ids.is_empty());
            assert!(preset.shader_ids.iter().all(|id| ids.contains(id)));
            assert_eq!(
                preset.shader_ids.iter().collect::<HashSet<_>>().len(),
                preset.shader_ids.len()
            );
        }
        for effect in &pack.effects {
            assert_eq!(Path::new(&effect.file_name).components().count(), 1);
            assert!(effect.file_name.ends_with(".fx"));
            assert_eq!(effect.resource_revision, pack.revision);
        }
        library.materialize().unwrap();
        for shader in library.shaders() {
            shader.validate().unwrap();
            let bytes = fs::read(&shader.source_path).unwrap();
            let identity = pack.effect(shader.id).unwrap();
            assert_eq!(format!("{:x}", Sha256::digest(bytes)), identity.sha256);
            let source = fs::read_to_string(&shader.source_path).unwrap();
            for parameter in &identity.parameters {
                assert!(
                    source.contains(&format!(
                        "uniform float {} = {:.6};",
                        parameter.key, parameter.default
                    )),
                    "metadata and FX defaults must agree"
                );
            }
        }
        assert!(library.current_root().join("PROVENANCE.md").is_file());
    }

    /// A backend may write a reviewed control as `key = number` in a
    /// configuration whose option names are global (vkBasalt does), so keys are
    /// unique across the pack and need no escaping.
    #[test]
    fn reviewed_controls_have_unique_safe_keys_and_valid_defaults() {
        let mut keys = HashSet::new();
        for effect in &starter_pack().effects {
            for parameter in &effect.parameters {
                assert!(
                    keys.insert(&parameter.key),
                    "{} is used by two effects",
                    parameter.key
                );
                assert!(parameter.key.starts_with("Basalto"));
                assert!(parameter.key.bytes().all(|b| b.is_ascii_alphanumeric()));
                assert!(parameter.min <= parameter.default && parameter.default <= parameter.max);
                assert!(parameter.step > 0.0);
            }
        }
    }

    #[test]
    fn materialization_is_repeatable_and_missing_assets_can_be_restored() {
        let directory = tempfile::tempdir().unwrap();
        let library = EmbeddedStarterLibrary::new(directory.path());
        library.materialize().unwrap();
        let first = library.shaders()[0].source_path.clone();
        let bytes = fs::read(&first).unwrap();
        library.materialize().unwrap();
        assert_eq!(fs::read(&first).unwrap(), bytes);
        fs::remove_file(&first).unwrap();
        library.materialize().unwrap();
        assert_eq!(fs::read(&first).unwrap(), bytes);
        // One file per effect, the manifest and the provenance note: nothing
        // else, such as a temporary copy, is left in the folder.
        assert_eq!(
            fs::read_dir(library.current_root()).unwrap().count(),
            starter_pack().effects.len() + 2
        );
    }

    #[test]
    fn earlier_registrations_are_recognized_and_their_files_left_alone() {
        let directory = tempfile::tempdir().unwrap();
        let library = EmbeddedStarterLibrary::new(directory.path());
        let current = library.shaders()[0].clone();
        let earlier = Shader {
            source_path: library.root(1).join(&starter_pack().effects[0].file_name),
            ..current.clone()
        };
        assert!(library.is_earlier_registration(&earlier));
        assert!(!library.is_earlier_registration(&current));
        for changed in [
            Shader {
                name: "Renamed".into(),
                ..earlier.clone()
            },
            Shader {
                source_path: library.root(9).join(&starter_pack().effects[0].file_name),
                ..current.clone()
            },
            Shader {
                source_path: library.root(1).join("Other.fx"),
                ..current.clone()
            },
        ] {
            assert!(!library.is_earlier_registration(&changed));
        }

        library.prepare_directories("1").unwrap();
        fs::write(&earlier.source_path, "revision 1 bytes").unwrap();
        library.materialize().unwrap();
        assert_eq!(
            fs::read_to_string(&earlier.source_path).unwrap(),
            "revision 1 bytes"
        );
        assert!(verified_starter_effect(&earlier)
            .unwrap_err()
            .contains("earlier included revision"));
        assert!(verified_starter_effect(&current).unwrap().is_some());
    }

    #[test]
    fn changed_content_is_preserved_and_blocks_missing_file_restoration() {
        let directory = tempfile::tempdir().unwrap();
        let library = EmbeddedStarterLibrary::new(directory.path());
        library.materialize().unwrap();
        let shaders = library.shaders();
        fs::write(&shaders[1].source_path, "user changes").unwrap();
        fs::remove_file(&shaders[0].source_path).unwrap();
        let message = library.materialize().unwrap_err();
        assert!(message.contains("preserved, not overwritten"));
        assert!(message.contains("Move or delete it, then choose Verify included effects"));
        assert_eq!(
            fs::read_to_string(&shaders[1].source_path).unwrap(),
            "user changes"
        );
        assert!(!shaders[0].source_path.exists());
    }

    #[test]
    fn rejects_relative_and_traversing_application_data_roots() {
        for root in ["relative", "/tmp/basalto/../other"] {
            assert!(EmbeddedStarterLibrary::new(root)
                .materialize()
                .unwrap_err()
                .contains("absolute"));
        }
    }

    #[test]
    fn rejects_redirected_directories_and_final_file_links() {
        use std::os::unix::fs::symlink;
        let directory = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        symlink(outside.path(), directory.path().join("library")).unwrap();
        let library = EmbeddedStarterLibrary::new(directory.path());
        assert!(library.materialize().unwrap_err().contains("redirected"));
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
        fs::remove_file(directory.path().join("library")).unwrap();
        library.materialize().unwrap();
        let path = library.shaders()[0].source_path.clone();
        let retained = outside.path().join("retained.fx");
        fs::copy(&path, &retained).unwrap();
        fs::remove_file(&path).unwrap();
        symlink(&retained, &path).unwrap();
        assert!(library.materialize().unwrap_err().contains("redirected"));
        assert!(retained.is_file());
    }
}
