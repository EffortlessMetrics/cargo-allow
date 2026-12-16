//! Keep each disposable Git repository inside its test directory, even
//! when the parent runs under a hook or a separate object database.
use std::process::Command;

pub fn isolated(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut cmd = Command::new(program);
    for key in [
        "GIT_DIR",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_INDEX_FILE",
        "GIT_WORK_TREE",
        "CARGO_ALLOW_ROOT",
    ] {
        cmd.env_remove(key);
    }
    cmd
}
