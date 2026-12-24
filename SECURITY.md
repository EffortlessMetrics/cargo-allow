# Security policy

## Report a vulnerability privately

Use either of these routes if a cargo-allow problem could expose data, change
a file unexpectedly or make an incomplete check look clean.

- Email [security@effortlessmetrics.com](mailto:security@effortlessmetrics.com).
- Use [GitHub private vulnerability reporting](https://github.com/EffortlessMetrics/cargo-allow/security/advisories/new).

Keep potential vulnerabilities out of public issues. Include the affected
version, platform, command, expected and actual behavior, and likely impact.
A small synthetic example or redacted excerpt helps. Leave out credentials,
private repositories, customer data and full logs.

For ordinary false positives and feature requests, use
[GitHub issues](https://github.com/EffortlessMetrics/cargo-allow/issues).
If you are unsure whether a finding has security impact, report it privately.

## How we respond

We acknowledge reports, assess impact and work on a fix or mitigation on a
best-effort basis. We coordinate disclosure privately with the reporter.
We make no time commitments for response, triage, remediation or disclosure.

We maintain the latest patch of the current stable minor. We fix forward
and consider backporting security fixes and severe regressions to that
maintained minor when feasible. The [support policy](SUPPORT.md) explains
the transition from 0.1.11 to 0.2 and the limits of rollback.

## Scope

Please report concerns about any of the following.

- A scan misses a required input or silently accepts an exception.
- A receipt, schema or exit status causes a failed check to be trusted.
- A policy, backup or report write changes the wrong file or loses data.
- A package, release workflow, credential or attestation may be compromised.
- Untrusted input causes a crash or an unexpected resource cost.
- A dependency advisory affects a shipped version or the release process.
  Report the underlying issue to the dependency maintainer as well.

## Release safeguards

CI uses cargo-deny to check dependency advisories. Dependabot proposes updates.
The [release workflow](.github/workflows/release.yml) uses a crates.io API
token through `CARGO_REGISTRY_TOKEN` for authorized publication. GitHub
Actions uses OIDC for provenance attestations. See the
[release runbook](docs/release/README.md) for the publication checks.
