<p align="center">
  <img src="https://raw.githubusercontent.com/EffortlessMetrics/cargo-allow/main/docs/assets/cargo-allow-checkmark.svg" alt="cargo-allow green checkmark logo" width="96" height="96">
</p>

# cargo-allow

Source-tree exception ledger and policy scanner for Rust repositories.

## First run

With published `0.1.11`, run `cargo-allow doctor` and `cargo-allow audit` in
the repository to inspect its setup and findings without changing policy.

With the **source candidate**, try the experimental `cargo-allow adopt` to
get one next step. Policy access is read-only. The scanner may cache results
under `target/cargo-allow/`. `cargo-allow --help` groups commands by task and
`cargo-allow reference` shows the options and maturity of this binary's commands.

Preview a starter ledger with `cargo-allow init --dry-run` or review existing
debt with `cargo-allow propose`. Plain `init` and `migrate` write policy by
default. After choosing [one bootstrap path](https://github.com/EffortlessMetrics/cargo-allow/blob/main/docs/getting-started.md#4-choose-one-bootstrap-path),
run `cargo-allow check --mode no-new`. If it fails, use `cargo-allow worklist`
to find what needs review.

The 0.2 defaults include assertions in Rust tests and the presence of
tracked files such as manifests, configuration and Markdown. A file finding
identifies a path for review. It makes no claim about the contents. Review
the [first-check example](https://github.com/EffortlessMetrics/cargo-allow/blob/main/docs/getting-started.md#what-the-default-check-counts)
before accepting any proposed debt.

## What this crate owns

This package builds the `cargo-allow` command-line interface. It wires together
source-tree inventory, Rust and non-Rust scanners, policy loading, matching,
diff posture, reports, receipts, evidence diagnostics, and worklist output.

## Who should use it

Most users should install and run this binary rather than depending on the
workspace libraries directly:

```bash
cargo install cargo-allow --locked
```

Use `cargo-allow` to audit existing exception debt, block new unreceipted
exceptions in CI, explain retained exceptions, review PR posture, and generate
bounded worklists for humans or agents.

## Claim boundary

`cargo-allow` scans repository files without executing project code. It does
not require Cargo metadata, compilation, rustc, Clippy, build scripts, proc
macro expansion, type analysis, MIR, or proof-tool execution.

## Stability

The CLI, policy schema, and artifact contracts are still hardening during the
0.x series. See the repository README and `docs/claim-boundaries.md` for the
current product documentation.

The 0.2 release set requires Rust 1.95. Raising the minimum requires a minor
release and explicit notice. Maintenance covers the latest patch of the
current stable minor. Linux GNU and Windows MSVC on x86-64 require current
CI and installation evidence. macOS is CI only.

See the [support policy](https://github.com/EffortlessMetrics/cargo-allow/blob/main/SUPPORT.md)
for rollback and backport limits. [Report security concerns privately](https://github.com/EffortlessMetrics/cargo-allow/blob/main/SECURITY.md).
Response is best-effort without time commitments.
