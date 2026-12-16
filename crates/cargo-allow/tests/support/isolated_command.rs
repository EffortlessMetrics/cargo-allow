//! Test children own their repository and policy selection. Apply overrides
//! after constructing the child (for example, a fixture's alternate index).
use std::process::Command;

// Git's repository-local settings (`git rev-parse --local-env-vars`).
// In particular, GIT_CONFIG can redirect writes by `git config` even when
// GIT_DIR and the index both belong to the fixture.
pub const REPOSITORY_ENV: [&str; 15] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_CONFIG",
    "GIT_CONFIG_PARAMETERS",
    "GIT_CONFIG_COUNT",
    "GIT_IMPLICIT_WORK_TREE",
    "GIT_GRAFT_FILE",
    "GIT_NO_REPLACE_OBJECTS",
    "GIT_REPLACE_REF_BASE",
    "GIT_PREFIX",
    "GIT_SHALLOW_FILE",
];

pub fn isolated(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(program);
    isolate_repository(&mut command);
    command
}

pub fn isolate_repository(command: &mut Command) -> &mut Command {
    for name in REPOSITORY_ENV {
        command.env_remove(name);
    }
    command
        .env_remove("CARGO_ALLOW_ROOT")
        .env_remove("CARGO_ALLOW_CONFIG")
        .env_remove("CARGO_ALLOW_MODE")
        .env_remove("CARGO_ALLOW_QUIET")
}
