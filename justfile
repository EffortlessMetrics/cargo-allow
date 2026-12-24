# Convenience recipes mirroring the commands documented in CONTRIBUTING.md.
# Optional: requires `just` (https://github.com/casey/just). `cargo`/`rustup`
# remain the source of truth.

# All phases of the local CI run must see the checkout containing this file.
# A hook can redirect both in-process Git readers and child commands.
# Standalone audit and check still honor the caller's selection.
checkout_env := "env -u GIT_DIR -u GIT_WORK_TREE -u GIT_INDEX_FILE -u GIT_COMMON_DIR " + \
            "-u GIT_OBJECT_DIRECTORY -u GIT_ALTERNATE_OBJECT_DIRECTORIES " + \
            "-u GIT_CONFIG -u GIT_CONFIG_PARAMETERS -u GIT_CONFIG_COUNT -u GIT_IMPLICIT_WORK_TREE " + \
            "-u GIT_GRAFT_FILE -u GIT_NO_REPLACE_OBJECTS -u GIT_REPLACE_REF_BASE -u GIT_PREFIX -u GIT_SHALLOW_FILE " + \
            "-u CARGO_ALLOW_ROOT -u CARGO_ALLOW_CONFIG -u CARGO_ALLOW_MODE -u CARGO_ALLOW_QUIET"

default:
    @just --list

fmt:
    cargo fmt --all

fmt-check:
    {{checkout_env}} cargo fmt --all --check

clippy:
    {{checkout_env}} cargo clippy --workspace --all-targets -- -D warnings

# Run the cargo-allow binary tests.
test-fast:
    {{checkout_env}} cargo test -p cargo-allow --bins --locked

# Run the cargo-allow binary and integration tests.
test-contract:
    {{checkout_env}} cargo test -p cargo-allow --tests --locked

# Run one cargo-allow integration target, e.g. just test-one spec_precommit_conformance
test-one suite:
    {{checkout_env}} cargo test -p cargo-allow --locked --test={{quote(suite)}}

# Run workspace tests and a separate documentation test pass.
test:
    {{checkout_env}} cargo test --workspace --locked
    {{checkout_env}} cargo test --doc --workspace

doc:
    {{checkout_env}} RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps

# Inspect the selected repository with your current settings.
audit:
    cargo run -p cargo-allow -- audit --format human

# Check the selected repository for new exceptions.
check:
    cargo run -p cargo-allow -- check --mode no-new

# Quick local checks for contributors with a warm Cargo cache.
pre-push:
    bash scripts/pre-push-meta-gate.sh

# Run workspace checks and save reports under target/cargo-allow/.
ci: fmt-check clippy test-fast test-contract test doc
    {{checkout_env}} cargo run -p cargo-allow -- audit --format json --output target/cargo-allow/audit.json
    {{checkout_env}} cargo run -p cargo-allow -- check --mode no-new --format markdown --receipt target/cargo-allow/check.receipt.json --output target/cargo-allow/check.md
