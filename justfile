# Convenience recipes mirroring the commands documented in CONTRIBUTING.md.
# Optional: requires `just` (https://github.com/casey/just). `cargo`/`rustup`
# remain the source of truth.

# Tests can call Git in process as well as via fixture helpers. Keep a hook's
# repository and policy selection out of test processes only.
test_env := "env -u GIT_DIR -u GIT_WORK_TREE -u GIT_INDEX_FILE -u GIT_COMMON_DIR " + \
            "-u GIT_OBJECT_DIRECTORY -u GIT_ALTERNATE_OBJECT_DIRECTORIES " + \
            "-u GIT_CONFIG -u GIT_CONFIG_PARAMETERS -u GIT_CONFIG_COUNT -u GIT_IMPLICIT_WORK_TREE " + \
            "-u GIT_GRAFT_FILE -u GIT_NO_REPLACE_OBJECTS -u GIT_REPLACE_REF_BASE -u GIT_PREFIX -u GIT_SHALLOW_FILE " + \
            "-u CARGO_ALLOW_ROOT -u CARGO_ALLOW_CONFIG -u CARGO_ALLOW_MODE -u CARGO_ALLOW_QUIET"

default:
    @just --list

fmt:
    cargo fmt --all

fmt-check:
    cargo fmt --all --check

clippy:
    cargo clippy --workspace --all-targets -- -D warnings

test-fast:
    {{test_env}} cargo test -p cargo-allow --bins --locked

test-contract:
    {{test_env}} cargo test -p cargo-allow --tests --locked

# Run one cargo-allow integration target, e.g. just test-one spec_precommit_conformance
test-one suite:
    {{test_env}} cargo test -p cargo-allow --locked --test={{quote(suite)}}

test:
    {{test_env}} cargo test --workspace --locked
    {{test_env}} cargo test --doc --workspace

doc:
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps

audit:
    cargo run -p cargo-allow -- audit --format human

check:
    cargo run -p cargo-allow -- check --mode no-new

# Quick local checks for contributors with a warm Cargo cache.
pre-push:
    bash scripts/pre-push-meta-gate.sh

# Broader local workspace checks. Hosted CI also verifies the merge candidate.
ci: fmt-check clippy test-fast test-contract test doc
    cargo run -p cargo-allow -- audit --format json --output target/cargo-allow/audit.json
    cargo run -p cargo-allow -- check --mode no-new --format markdown --receipt target/cargo-allow/check.receipt.json --output target/cargo-allow/check.md
