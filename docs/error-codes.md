# Error Codes

`allow_core::CargoAllowError` exposes a stable `code()` in addition to its
structured `kind()` and human-readable message. Downstream tooling should
branch on the code or kind, not on rendered message text.

`CargoAllowError` intentionally does not implement `PartialEq` or `Eq`.
Human-readable messages are operator-facing; the current rendering remains
available for existing callers but is not a durable machine contract. Consumers
should compare `kind()`, `code()`, and structured fields instead.

## Process exit codes

The `cargo-allow` binary maps failures to process exit codes as follows:

| Exit | Meaning |
| --- | --- |
| `0` | Successful command. |
| `1` | Policy/check/diff gate failure, or runtime / configuration / validation / IO / invariant failure. |
| `2` | Operator invocation / usage failure: Clap parse errors, or structured `CargoAllowErrorKind::Usage` (`E0001_USAGE`). |

Exit `2` means the command rejected the invocation. Check the flags,
required arguments and any supplied plan. A valid plan can become stale
between `why --plan` and `add --from-plan`. Clap or the structured error
kind determines the exit code. Policy violations and internal errors exit
`1` instead.

Policy-gate failures in `check` / `diff` still exit `1` from those command
handlers. Structured usage errors that reach `main` share exit `2` with Clap.

Screening note: failures that Clap itself rejects **before `main`** — invalid
values for validated enum flags such as `--kind <KIND>` or `--item-kind
<ITEM_KIND>`, unknown flags, missing required arguments — render in Clap's own
format (`error: invalid value ...` followed by `For more information, try
'--help'.`). They exit `2` but carry **no `error[E...]` code and no `Next:`
line**, because no `CargoAllowError` exists yet. Screeners must treat
"exit 2 without an `error[E...]` prefix" as a Clap-level usage rejection, not
as a missing code.

## Registry

| Code | Kind | Meaning |
| --- | --- | --- |
| `E0001_USAGE` | `usage` | Invalid invocation, incompatible options or a [rejected add plan](#rejected-add-plans). |
| `E0002_INVALID_CONFIG` | `invalid_config` | Missing or invalid runtime configuration. |
| `E0003_INVALID_POLICY` | `invalid_policy` | Missing policy ledger, or invalid or malformed policy ledger, schema, or policy value. |
| `E0004_INVENTORY` | `inventory` | Source inventory discovery or access failure. |
| `E0005_SCAN` | `scan` | Source scanning or source-file read failure. |
| `E0006_POLICY_VIOLATION` | `policy_violation` | The selected policy mode rejected findings or posture. |
| `E0007_ARTIFACT` | `artifact` | Artifact rendering, receipt, or policy-write failure. |
| `E0008_INTERNAL` | `internal` | An internal invariant or implementation failure. |
| `E0009_UNKNOWN` | `unknown` | A legacy or not-yet-classified error. |
| `E0010_UNSUPPORTED` | `unsupported` | The requested capability, platform, or tool contract is not supported. |
| `E0011_INSTRUMENT_FAILURE` | `instrument_failure` | An external tool or process failed to provide usable evidence. |

Codes are append-only and are never reused for a different failure class.
Adding a new code is compatible with consumers that handle the existing
`#[non_exhaustive]` error-kind enum conservatively. The `unknown` code remains
for `CargoAllowError::new` and other compatibility paths until those call sites
can be assigned a more specific kind.

## Located diagnostics

When a parser has source text and a TOML byte span, `CargoAllowError::location()`
returns an optional `CargoAllowErrorLocation` with the source path and one-based
line and character column. The human-readable message remains operator-facing
for existing callers; machine consumers should use `code()`, `kind()`, and
`location()` instead of parsing `Display` output. Errors created without a
source span continue to return `None`.

## Validation diagnostics

Policy validation errors expose `CargoAllowError::diagnostics()` as a stable
machine-readable list. Each `CargoAllowDiagnostic` carries its error code,
category, severity, optional source path/span, allow-entry ID, validation field,
message, help text, and causes. Aggregated validation keeps one diagnostic per
independent failure; the existing `Display` text remains an operator-oriented
summary for compatibility.

## Rejected add plans

On the unreleased CLI, `add --from-plan` keeps `E0001_USAGE` and exit
status `2` for a malformed envelope or a stale plan. The code identifies a
rejected invocation.
To decide how to recover, use the fields in a fresh
`--command-summary-output` file from that invocation. Choose a destination
inside the selected source tree. When running from another directory,
use an absolute path under `--root`.

| Reason for refusal | `result_class` | `currentness` | Recovery |
| --- | --- | --- | --- |
| Invalid JSON, unsupported plan generation, or unusable binding format | `malformed_input` | `not_probed` | Check the plan file and its producer. |
| A recorded binding differs from the live selection, the target is absent or ambiguous, or the finding is no longer `New` | `stale_input` | `stale` | Check the selected repository, ledger and current findings before planning again. |

Keep the named objects and field types from [the v1
schema](schemas/add-finding-plan.schema.json). A positional array cannot
replace the plan, repository, policy, finding or outcome. Include each
identity and selector key exactly once, even when its value is null.
Repeated keys make a plan ambiguous even when both values agree.

Use the canonical name in `finding.kind`. For example, `why --kind indexing`
writes `panic` in the saved plan. Putting the alias `indexing` in that file
makes the plan malformed. A kind the CLI cannot recognize still returns
`E0009_UNKNOWN` and exit status `1`. Check the producer and CLI versions
before retrying.

Use one-based coordinates. A missing binding or a zero column is
malformed. A valid column that differs from the live finding is stale.
To regenerate the plan, use `why --plan` with the original root, policy
and inventory settings.

Both summaries keep `reason.code` equal to `E0001_USAGE`. Staleness
requires a live comparison. It establishes a mismatch without certifying
the origin of the supplied plan. The summary keeps `completeness` at
`unknown` and `posture` at `blocking`. Its `review_stale_input` action
requires a decision. Treat the displayed guidance as text and never
execute it as shell input in automation.

Rust callers can use `CargoAllowError::is_stale_input()` alongside
`kind()`. The CLI still reports the error on stderr if it cannot save a
summary. A rejected plan leaves the ledger unchanged and produces no new
application receipt. See [Manage an exception](how-to/manage-an-exception.md)
for the recovery steps.
