//! Replay trusted fixture output through the shell targeted by the renderer.

use super::repository_environment;
use std::path::Path;
use std::process::{Command, Output};

// Isolate children only: tests may run concurrently in the same parent process.
pub(super) fn isolated(mut command: Command) -> Command {
    repository_environment::isolate_repository(&mut command);
    for name in ["CARGO_ALLOW_ROOT", "CARGO_ALLOW_CONFIG", "ENV", "BASH_ENV"] {
        command.env_remove(name);
    }
    command.env("NO_COLOR", "1");
    command
}

pub(super) fn run_printed_command(
    cwd: &Path,
    printed: &str,
) -> Result<Output, Box<dyn std::error::Error>> {
    let binary_dir = Path::new(env!("CARGO_BIN_EXE_cargo-allow"))
        .parent()
        .ok_or("cargo-allow test binary has no parent directory")?;
    let mut search_path = vec![binary_dir.to_path_buf()];
    if let Some(ambient_path) = std::env::var_os("PATH") {
        search_path.extend(std::env::split_paths(&ambient_path));
    }
    #[cfg(windows)]
    let shell = {
        use std::os::windows::process::CommandExt;

        let mut command = Command::new("cmd.exe");
        // The existing renderer targets cmd.exe, not PowerShell. raw_arg avoids
        // Rust's C-argv escaping changing the command under test; /S removes
        // only the wrapper quotes. The printed command is otherwise unchanged.
        command
            .args(["/D", "/V:OFF", "/S", "/C"])
            .raw_arg(format!("\"{printed}\""))
            .env("PATHEXT", ".EXE");
        command
    };
    #[cfg(not(windows))]
    let shell = {
        let mut command = Command::new("sh");
        command.arg("-c").arg(printed);
        command
    };
    Ok(isolated(shell)
        .current_dir(cwd)
        .env("PATH", std::env::join_paths(search_path)?)
        .output()?)
}
