# Support

The [support matrix](docs/support-matrix.toml) records the evidence behind
each platform and channel. The [matrix tests](crates/cargo-allow/tests/support_matrix.rs)
compare its version, runner and schema entries with the workspace and CI.
Use the [command maturity table](docs/status/SUPPORT_TIERS.md#command-maturity)
to check whether a command is available on the stable channel.

## Versions

| Channel | Version | Installable | Evidence |
| --- | --- | --- | --- |
| Published stable and rollback baseline | `0.1.11` | yes | `cargo install cargo-allow --version 0.1.11 --locked` |
| Published prerelease | `0.2.0-rc.1` | yes | [Pilot and incident record](docs/release/0.2.0-rc.1.md) |
| Source candidate | `0.2.0` | **no** | workspace version on `main`; deliberately unpublished pending the 0.2.0 blocker set ([#2501](https://github.com/EffortlessMetrics/cargo-allow/issues/2501), [`docs/release/0.2.0.md`](docs/release/0.2.0.md)) |

Installing from `main` produces `cargo-allow 0.2.0`, which is a pre-release
candidate. Do not treat it as a published release.

## Rust version

For a fresh **0.1.11** install, use Rust **1.88.0 or newer**. The published
manifest declares 1.85. Locked installs on Linux x86_64 failed with
`E0658` on Rust 1.85.0, 1.86.0 and 1.87.0. The published `allow-policy`
0.1.11 uses a let chain in `src/entry_validation.rs` at line 115. Rust
1.88.0 built the locked package and the installed binary reported
`cargo-allow 0.1.11`. Keep a verified copy for [rollback](docs/how-to/upgrade-and-rollback-0.1.11-to-0.2.0.md#4-rollback-journey).
This corrects the installation advice in the historical 0.1.11 release notes.

The prerelease and current source candidate require Rust 1.95.
The workspace declares the candidate minimum
under `[workspace.package]`.

The full CI route pins the `msrv` job and `RUSTUP_TOOLCHAIN` to 1.95.0.
It runs `cargo check --locked --all-targets` over the thirteen-package
cargo-allow release set, plus `cargo test -p cargo-allow --bins --locked`.
The complete release-set suite also runs on stable. The separate cargo-intent
and cargo-proof products have no MSRV claim here.

Two guards keep that honest, because a pin can be stated correctly and still be
overridden at run time. `scripts/check-msrv-consistency.sh` proves the MSRV is
stated identically in the CI pin, the build cache key, the attested release
manifest, and the job's `RUSTUP_TOOLCHAIN`. `scripts/check-msrv-resolved.sh`
then asks the resolved compiler what it is and fails the job unless it reports
the declared MSRV series.

## Platforms

The full proof route runs `test-core-platforms` with the release-set suite
and a semantic fixture. The route can narrow for eligible changes. A skipped
job supplies no new platform evidence. The matrix keeps macOS coverage
bounded (`ci_proven_bounded`) because both macOS targets remain outside
the selected final platform claims. Their CI suites include the scan cache.

| Target | Tier | Runner on the full route |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | ci_proven | `ubuntu-latest` |
| `x86_64-pc-windows-msvc` | ci_proven | `windows-latest` |
| `aarch64-apple-darwin` | ci_proven_bounded | `macos-26` |
| `x86_64-apple-darwin` | ci_proven_bounded | `macos-15-intel` |

The separate `package-smoke` job checks the Linux candidate on `ubuntu-22.04`
against a glibc 2.35 baseline. The post-publication `install-smoke` matrix
covers `ubuntu-latest`, `windows-latest` and `macos-latest`. Each release
requires evidence from its own selected candidate.

## Installation channels

| Channel | Available | Notes |
| --- | --- | --- |
| crates.io | yes | The gated publisher uses `CARGO_REGISTRY_TOKEN`. See [publication and installation checks](docs/release/README.md). |
| Prebuilt binary archives | no | tracked by [#2464](https://github.com/EffortlessMetrics/cargo-allow/issues/2464) / [#2474](https://github.com/EffortlessMetrics/cargo-allow/issues/2474) |
| `cargo-binstall` | no | tracked by [#2481](https://github.com/EffortlessMetrics/cargo-allow/issues/2481); depends on the archives |

## Artifact schemas

The matrix lists the CLI artifact IDs checked against
`allow_report::ARTIFACT_CONTRACTS`. Read each artifact's `schema_id` and
`schema_version` against the [schema catalog](docs/schemas/README.md).
Release evidence and command reports have separate version histories.

## Security

Vulnerability reporting and response targets are documented in [`SECURITY.md`](SECURITY.md).

## Not yet decided

These are support **policy** questions. They are listed as open rather than
given plausible defaults, because publishing a commitment the project has not
agreed to would be worse than publishing none:

- how many published releases receive fixes;
- whether fixes are backported to the previous minor, or fix-forward only;
- which `ci_proven` platforms are *committed* support versus best-effort;
- whether raising the MSRV requires a minor bump, and with what notice.

Until these are decided, treat the tables above as a description of executed
evidence, not as a guarantee.
