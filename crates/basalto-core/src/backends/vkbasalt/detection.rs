//! Where a usable vkBasalt is: the build Basalto includes and manages, or a
//! system install found in the directories the Vulkan loader searches for
//! implicit layers. Also the environment that makes the loader find the
//! managed build for one launch, without registering it for the whole system.
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use crate::{
    domain::{BackendAvailability, BackendDetection, InGameOverlay, SystemContext},
    infrastructure::active_managed_vkbasalt,
};

use super::overlay::TOGGLE_KEY;

/// One managed-runtime check answers every detection question. That check
/// re-verifies the installed managed files byte for byte, so it runs once
/// per detection rather than once per question.
pub(super) fn detect(context: &SystemContext) -> BackendDetection {
    let managed = active_managed_vkbasalt(context);
    // Only Basalto's managed build applies rewritten files to a running
    // game and has the in-game overlay; a system install has neither.
    let managed_build_active = matches!(managed, Ok(Some(_)));
    let detected_path = match &managed {
        Ok(Some(directory)) => Some(directory.join("vkBasalt.json")),
        Err(_) => None,
        Ok(None) => manifest_candidates(context)
            .into_iter()
            .find(|candidate| context.file_exists(candidate)),
    };
    let availability = match managed {
        Err(reason) => BackendAvailability::Unavailable { reason },
        Ok(_) if detected_path.is_some() => BackendAvailability::Available,
        Ok(_) => missing_manifest(context),
    };
    BackendDetection {
        availability,
        detected_path,
        live_updates: managed_build_active,
        in_game_overlay: managed_build_active.then(|| InGameOverlay {
            toggle_key: TOGGLE_KEY.into(),
        }),
        // Basalto includes a vkBasalt build whether or not it is enabled.
        managed_build: true,
    }
}

/// The manifest files of a system install, in the order the Vulkan loader
/// searches its implicit layer directories.
fn manifest_candidates(context: &SystemContext) -> Vec<PathBuf> {
    let mut manifest_directories =
        if let Some(overrides) = &context.implicit_layer_override_directories {
            overrides.clone()
        } else {
            let mut directories = context.additional_implicit_layer_directories.clone();
            add_layer_directory(&mut directories, &context.user_config_directory);
            for directory in &context.system_config_directories {
                add_layer_directory(&mut directories, directory);
            }
            directories.push(PathBuf::from("/etc/vulkan/implicit_layer.d"));
            add_layer_directory(&mut directories, &context.user_data_directory);
            for directory in &context.system_data_directories {
                add_layer_directory(&mut directories, directory);
            }
            directories.extend([
                PathBuf::from("/usr/local/share/vulkan/implicit_layer.d"),
                PathBuf::from("/usr/share/vulkan/implicit_layer.d"),
            ]);
            directories
        };
    let mut seen = HashSet::new();
    manifest_directories.retain(|directory| seen.insert(directory.clone()));

    manifest_directories
        .into_iter()
        .flat_map(|directory| {
            [
                directory.join("VkLayer_vkb_post_processing.json"),
                directory.join("vkBasalt.json"),
            ]
        })
        .collect()
}

fn add_layer_directory(directories: &mut Vec<PathBuf>, base: &Path) {
    if !base.as_os_str().is_empty() {
        directories.push(base.join("vulkan").join("implicit_layer.d"));
    }
}

fn missing_manifest(context: &SystemContext) -> BackendAvailability {
    if let Some(directories) = &context.implicit_layer_override_directories {
        let searched = if directories.is_empty() {
            "no directories (the variable is empty)".into()
        } else {
            directories
                .iter()
                .map(|directory| directory.display().to_string())
                .collect::<Vec<_>>()
                .join(":")
        };
        BackendAvailability::Unavailable {
            reason: format!(
                "vkBasalt manifest was not found in the directories selected by VK_IMPLICIT_LAYER_PATH: {searched}"
            ),
        }
    } else {
        BackendAvailability::Unavailable {
            reason: "vkBasalt Vulkan layer manifest was not found in the user or system Vulkan layer directories"
                .into(),
        }
    }
}

/// The variable, and its value, that puts the managed build's layer
/// `directory` first in the loader's search for the launched game. The
/// directories the user's environment already names are kept after it.
pub(super) fn managed_layer_environment(
    context: &SystemContext,
    directory: PathBuf,
) -> Result<(String, String), String> {
    let (key, inherited) = if let Some(paths) = &context.implicit_layer_override_directories {
        ("VK_IMPLICIT_LAYER_PATH", paths)
    } else {
        (
            "VK_ADD_IMPLICIT_LAYER_PATH",
            &context.additional_implicit_layer_directories,
        )
    };
    let paths = std::iter::once(directory).chain(inherited.iter().cloned());
    let value = std::env::join_paths(paths)
        .map_err(|e| format!("Cannot represent managed Vulkan layer path: {e}"))?
        .into_string()
        .map_err(|_| "Managed Vulkan layer path must be UTF-8.")?;
    Ok((key.into(), value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::context;

    #[test]
    fn the_managed_layer_directory_is_put_before_the_inherited_loader_paths() {
        let mut context = SystemContext {
            additional_implicit_layer_directories: vec!["/other layers".into()],
            ..SystemContext::default()
        };
        assert_eq!(
            managed_layer_environment(&context, "/managed/layers".into()).unwrap(),
            (
                "VK_ADD_IMPLICIT_LAYER_PATH".into(),
                "/managed/layers:/other layers".into()
            )
        );
        context.implicit_layer_override_directories = Some(vec!["/override".into()]);
        assert_eq!(
            managed_layer_environment(&context, "/managed/layers".into()).unwrap(),
            (
                "VK_IMPLICIT_LAYER_PATH".into(),
                "/managed/layers:/override".into()
            )
        );
        assert!(managed_layer_environment(&context, "/unrepresentable:colon".into()).is_err());
    }

    #[test]
    fn invalid_managed_selection_blocks_external_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("backends/vkbasalt");
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(base.join("selection.json"), "invalid").unwrap();
        let context = SystemContext {
            application_data_directory: dir.path().into(),
            user_data_directory: "/external".into(),
            existing_paths: vec!["/external/vulkan/implicit_layer.d/vkBasalt.json".into()],
            ..SystemContext::default()
        };
        let detection = detect(&context);
        assert!(!detection.availability.is_available());
        assert!(detection.detected_path.is_none());
        assert!(!detection.live_updates);
        assert_eq!(detection.in_game_overlay, None);
        // The included build exists even when its selection cannot be read.
        assert!(detection.managed_build);
    }

    #[test]
    fn detects_the_first_manifest_in_loader_search_order() {
        let manifest = "vulkan/implicit_layer.d/VkLayer_vkb_post_processing.json";
        let layer_override = PathBuf::from("/opt/vulkan-layers/VkLayer_vkb_post_processing.json");
        // A system manifest is always present too: each case must win over it.
        let system = PathBuf::from("/usr/share").join(manifest);
        let cases = [
            (
                "XDG data home",
                SystemContext {
                    user_data_directory: "/home/demo/.local/share".into(),
                    ..SystemContext::default()
                },
                PathBuf::from("/home/demo/.local/share").join(manifest),
            ),
            (
                "XDG config home",
                SystemContext {
                    user_config_directory: "/home/demo/.config".into(),
                    ..SystemContext::default()
                },
                PathBuf::from("/home/demo/.config").join(manifest),
            ),
            (
                "XDG data directories",
                SystemContext {
                    system_data_directories: vec!["/opt/share".into()],
                    ..SystemContext::default()
                },
                PathBuf::from("/opt/share").join(manifest),
            ),
            (
                "VK_IMPLICIT_LAYER_PATH replaces standard directories",
                SystemContext {
                    implicit_layer_override_directories: Some(vec!["/opt/vulkan-layers".into()]),
                    ..SystemContext::default()
                },
                layer_override.clone(),
            ),
            (
                "VK_ADD_IMPLICIT_LAYER_PATH precedes standard directories",
                SystemContext {
                    additional_implicit_layer_directories: vec!["/opt/vulkan-layers".into()],
                    ..SystemContext::default()
                },
                layer_override,
            ),
        ];
        for (case, mut context, expected) in cases {
            context.existing_paths = vec![system.clone(), expected.clone()];
            // A system install: found, without live updates or an overlay.
            // The included build is not enabled, but Basalto still has it.
            assert_eq!(
                detect(&context),
                BackendDetection {
                    managed_build: true,
                    ..BackendDetection::available().with_detected_path(expected)
                },
                "{case}"
            );
        }
    }

    #[test]
    fn implicit_layer_override_without_the_manifest_is_explained() {
        // Installed for the whole system, where the override does not look.
        let context = SystemContext {
            implicit_layer_override_directories: Some(vec!["/opt/vulkan-layers".into()]),
            ..context().system_vkbasalt().build()
        };
        let detection = detect(&context);
        assert_eq!(detection.detected_path, None);
        assert!(matches!(
            detection.availability,
            BackendAvailability::Unavailable { reason }
                if reason.contains("VK_IMPLICIT_LAYER_PATH")
        ));
    }
}
