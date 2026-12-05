use std::collections::HashMap;

use crate::domain::{Shader, ShaderId};

/// Whether the game's launch target only asks an already-running launcher to
/// start the game (a `-applaunch` request, native or Flatpak). The game then runs
/// as a child of the launcher, outside the environment and process Basalto starts.
pub fn launches_through_running_launcher(game: &crate::domain::Game) -> bool {
    let arguments = game.arguments();
    let program_name = game
        .program()
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    let has_app_launch = arguments.iter().any(|argument| argument == "-applaunch");
    has_app_launch
        && (matches!(program_name, "steam" | "steam.sh")
            || (program_name == "flatpak"
                && arguments
                    .iter()
                    .any(|argument| argument == "com.valvesoftware.Steam")))
}

pub fn shader_map(shaders: &[Shader]) -> HashMap<ShaderId, &Shader> {
    shaders.iter().map(|shader| (shader.id, shader)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        domain::{ExecutionEnvironment, GraphicsApi},
        test_support::game,
    };

    #[test]
    fn recognizes_native_and_flatpak_launcher_requests() {
        let game = |program: &str, arguments: Vec<&str>| {
            game(program)
                .name("Launcher request")
                .arguments(arguments)
                .environment(ExecutionEnvironment::Unknown)
                .api(GraphicsApi::Unknown)
                .build()
        };

        assert!(launches_through_running_launcher(&game(
            "/usr/bin/steam",
            vec!["-applaunch", "42"]
        )));
        assert!(launches_through_running_launcher(&game(
            "/usr/bin/flatpak",
            vec!["run", "com.valvesoftware.Steam", "-applaunch", "42"]
        )));
        assert!(!launches_through_running_launcher(&game(
            "/usr/bin/demo",
            vec!["-applaunch", "42"]
        )));
    }
}
