use std::{env, path::PathBuf};

use crate::domain::SystemContext;

pub fn detect_system_context(application_data_directory: PathBuf) -> SystemContext {
    let executable_search_paths = env::var_os("PATH")
        .map(|value| env::split_paths(&value).collect())
        .unwrap_or_default();
    let home_directory = non_empty_path("HOME");
    let user_config_directory = non_empty_path("XDG_CONFIG_HOME")
        .or_else(|| home_directory.as_ref().map(|home| home.join(".config")))
        .unwrap_or_else(|| application_data_directory.clone());
    let user_data_directory = non_empty_path("XDG_DATA_HOME")
        .or_else(|| {
            home_directory
                .as_ref()
                .map(|home| home.join(".local/share"))
        })
        .unwrap_or_else(|| application_data_directory.clone());
    let system_config_directories =
        path_list("XDG_CONFIG_DIRS").unwrap_or_else(|| vec![PathBuf::from("/etc/xdg")]);
    let system_data_directories = path_list("XDG_DATA_DIRS").unwrap_or_else(|| {
        vec![
            PathBuf::from("/usr/local/share"),
            PathBuf::from("/usr/share"),
        ]
    });
    let implicit_layer_override_directories = override_path_list("VK_IMPLICIT_LAYER_PATH");
    let additional_implicit_layer_directories =
        path_list("VK_ADD_IMPLICIT_LAYER_PATH").unwrap_or_default();

    SystemContext {
        executable_search_paths,
        implicit_layer_override_directories,
        additional_implicit_layer_directories,
        existing_paths: Vec::new(),
        application_data_directory,
        user_config_directory,
        user_data_directory,
        system_config_directories,
        system_data_directories,
        home_directory,
    }
}

fn override_path_list(name: &str) -> Option<Vec<PathBuf>> {
    env::var_os(name).map(|value| {
        env::split_paths(&value)
            .filter(|path| !path.as_os_str().is_empty())
            .collect()
    })
}

fn non_empty_path(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn path_list(name: &str) -> Option<Vec<PathBuf>> {
    env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(|value| {
            env::split_paths(&value)
                .filter(|path| !path.as_os_str().is_empty())
                .collect()
        })
        .filter(|paths: &Vec<PathBuf>| !paths.is_empty())
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt};

    use super::*;

    #[test]
    fn executable_search_ignores_a_regular_file_without_execute_permission() {
        let directory = tempfile::tempdir().unwrap();
        let program = directory.path().join("demo-program");
        fs::write(&program, "not an executable yet").unwrap();
        let context = SystemContext {
            executable_search_paths: vec![directory.path().into()],
            ..SystemContext::default()
        };

        assert_eq!(context.find_executable("demo-program"), None);

        let mut permissions = fs::metadata(&program).unwrap().permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&program, permissions).unwrap();
        assert_eq!(context.find_executable("demo-program"), Some(program));
    }
}
