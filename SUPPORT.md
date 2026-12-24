# cargo-allow support

Use the latest patch of the current stable minor. Today that is **0.1.11**.
Check your binary with `cargo-allow --version`. A checkout that reports
`0.2.0` is still a candidate.

## Which version to use

| Version | Role | What to expect |
| --- | --- | --- |
| `0.1.11` | Current stable | Keep this pin in shared CI until 0.2 is promoted. After promotion it becomes a rollback reference only. |
| `0.2.0-rc.1` | Public pilot | Use only for opt-in evaluation. The [incident record](docs/release/incidents/2026-08-24-rc1-tag-movement.md) explains the tag history. The RC has no maintenance line. |
| `0.2.0` | Unpublished candidate | Evaluate in a disposable checkout. Promotion and platform qualification are still pending under [#2501](https://github.com/EffortlessMetrics/cargo-allow/issues/2501). |

## Maintenance and security

We maintain the latest patch of the current stable minor until the next
stable minor is promoted. Earlier patches and older minor lines reach end of
life. There is no separate security-only line.

We fix forward. We consider backporting security fixes and severe regressions
to the maintained minor when feasible. Every release requires fresh
qualification. Keeping a [rollback path](docs/how-to/upgrade-and-rollback-0.1.11-to-0.2.0.md)
does not extend maintenance.

[Report security concerns privately](SECURITY.md). We acknowledge, assess
and work to resolve reports on a best-effort basis without time commitments.

## Rust versions

The **0.2 release set requires Rust 1.95**. Raising the minimum requires a
minor release and explicit notice. Check the release notes before upgrading.
This policy applies to cargo-allow. The experimental cargo-intent and
cargo-proof products have separate policies.

For a fresh locked build of 0.1.11, use Rust **1.88.0 or newer**. Its
manifest declares 1.85. The locked version of `allow-policy` uses
[syntax that requires 1.88](docs/getting-started.md#1-install-prerequisites).
Keep the verified older binary and a copy of your policy before upgrading.

## Platforms

We support x86-64 Linux GNU and Windows MSVC for 0.2 while CI and the exact
installation checks for that release remain current. If either check is
missing or stale, treat that platform as unverified for the release.

| Target | Current evidence | 0.2 commitment |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | Release-set tests, compiler floor and isolated candidate install | Conditional on verified installation |
| `x86_64-pc-windows-msvc` | Release-set tests on Windows | Conditional on verified installation |
| `aarch64-apple-darwin` | Release-set tests on Apple Silicon | CI only |
| `x86_64-apple-darwin` | Release-set tests on Intel | CI only |

The [CI workflow](.github/workflows/ci.yml) runs `test-core-platforms`,
including the persistent scan-cache fixture on both macOS runners. The
`msrv` job checks the resolved compiler and the thirteen packages in the
cargo-allow release set on Rust 1.95.0. A platform test run alone cannot
establish that the published crate installs.

## Installation channels

The supported distribution route is crates.io. The current stable command
is `cargo install cargo-allow --version 0.1.11 --locked`. Prebuilt archive
installation and `cargo-binstall` are outside the 0.2 support commitment.

The [release workflow](.github/workflows/release.yml) uses
`CARGO_REGISTRY_TOKEN` for authorized crates.io uploads and OIDC for
provenance attestations. The `install-smoke` job verifies published packages
on Linux and Windows. See the [release runbook](docs/release/README.md).

## Policy and evidence

The [support matrix](docs/support-matrix.toml) records the
[maintainer decision](https://github.com/EffortlessMetrics/cargo-allow/issues/3777#issuecomment-8037252531)
separately from platform evidence, artifact schemas and final release
selection. Recheck the policy on promotion, changes to security response,
backports, platform or channel changes, evidence expiry and compiler changes.
