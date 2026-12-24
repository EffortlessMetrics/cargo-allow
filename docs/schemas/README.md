# cargo-allow JSON Schemas

These schemas describe machine-readable cargo-allow artifacts. They are local
contracts for source-tree policy scans; they do not imply build, type,
macro-expansion, or proof-level coverage.

## Reusable component contracts

The [command-case evidence family](cargo-allow.command-case-evidence.v1.schema.json)
contains the #3149 migration catalogue, caller-pinned expected context, retained
first-family bundle, the #4724 read-only presentation invocations, and native
admission projection. See the
[collection and readback contract](../release/core-command-migration-evidence.md).
It preserves the complete denominator and distinguishes semantic validity from
Partial qualification; neither collection nor readback establishes installation,
trusted-worker custody, or publication authority.
Actual first-family and presentation context, bundle, and admission outputs
are checked against this schema. Presentation admission binds native human
summary prefixes but keeps unparsed human detail and terminal semantics
incomplete; a matching summary sidecar cannot prove those surfaces.

The [final registry preflight](cargo-allow.final-registry-preflight.v1.schema.json)
(`cargo-allow.final-registry-preflight.v1`) is produced by
`allow_report::evaluate_final_registry_preflight_v1` and its canonical renderer.
See the [producer and consumer contract](../release/final-registry-preflight-v1.md).
It is a pure feasibility component; there is no CLI or live provider in this generation.

The [release operation authority](cargo-allow.release-operation-authority.v1.schema.json)
(`cargo-allow.release-operation-authority.v1`) is the reusable closed schema
family for the canonical #3940 final-release operation identity, append-only
event envelope, current head, and aggregate evaluation. It is pure semantic
authority; provider-specific children compose it and no external action is
performed by the model.

The [GitHub Release journal](cargo-allow.github-release-journal.v1.schema.json)
(`cargo-allow.github-release-journal.v1`) is the reusable closed schema
family for the crash-consistent GitHub Release mutation history of one exact
final-release operation: draft creation, exact asset uploads, actual-state
reconciliation, and one-way public finalization. It is pure source-controlled
semantics; no real GitHub Release is created, edited, published, or deleted
by the model.

The [GitHub Release checkpoint](cargo-allow.github-release-checkpoint.v1.schema.json)
(`cargo-allow.github-release-checkpoint.v1`) is the reusable closed schema
family for remotely durable, independently readable checkpoints per GitHub
Release journal prefix. It proves durability across total runner loss; it
performs no provider call and mutates no external state.

The [release authorization](cargo-allow.release-authorization.v1.schema.json)
(`cargo-allow.release-authorization.v1`) is produced by
`allow_report::compile_release_authorization_v1` and its canonical renderer.
See the [producer and consumer contract](../release/release-authorization-v1.md).
It is a pure compilation component; it models authority without granting or
executing it.

The [authorization custody](cargo-allow.release-authorization-custody.v1.schema.json)
(`cargo-allow.release-authorization-custody.v1`) models the out-of-tree custody
record for one immutable authorization. The companion
[authorization consumption](cargo-allow.release-authorization-consumption.v1.schema.json)
(`cargo-allow.release-authorization-consumption.v1`) records one append-only
selection or terminal consumption observation. Both are structural reusable
components; neither grants authority or performs release work.

The [release experience](cargo-allow.release-experience.v1.schema.json)
(`cargo-allow.release-experience.v1`) is produced by
`allow_report::evaluate_release_experience_v1` and its canonical renderer.
See the [producer and consumer contract](../release/release-experience-v1.md).
It is a pure evaluation component; it installs nothing and executes no candidate.

The [release impact receipt](cargo-allow.release-impact.v1.schema.json)
(`cargo-allow.release-impact.v1`) is produced by
`allow_report::classify_release_impact_v1` and its canonical renderer, consumed
by the ci.yml release-impact routing graph (#3794). It is the typed
release-sensitive routing decision for one exact base/head/merge-base subject,
compiled from checked repository inventories: the checked path rules, the #3786
semantic-owner inventory, and the generation-2 package topology
include/file-list authority. An unmatched path or unresolved semantic owner
classifies as `unknown` and requires the rehearsal. It is a pure routing
component; it selects proof only, grants no release authority, invokes no Cargo
metadata, rustc, network, or repository code, and never carries token context.
The companion rehearsal observation (`cargo-allow.release-rehearsal-observation.v1`)
and terminal aggregate (`cargo-allow.release-rehearsal-required.v1`) are typed
in `allow_report::artifacts::release_impact_v1` and validated by their Rust
contracts; their routing laws fail closed on missing, skipped, cancelled,
stale, or contradictory evidence.

| Component | Schema ID | Producer |
|---|---|---|
| [Resolved source-exception configuration](resolved-cargo-allow-config-v1.schema.json) | `cargo-allow.resolved-config.v1` | `allow_policy::resolve_cargo_allow_config_v1`, rendered by `allow_report::render_resolved_cargo_allow_config_json` |

The resolved-config component is intentionally not a standalone command
artifact and is therefore not registered in `ARTIFACT_CONTRACTS`. It gives
future command artifacts one portable, versioned configuration subject without
claiming that current command consumers have already been cut over. The v1
adapter retains the current fallback and marks its multi-pass observation as
partial; #3876 owns single-resolution command consumption.

| Artifact | Schema ID | Producer |
|---|---|---|
| Core adoption plan | `cargo-allow.core-adoption-plan.v1` | `cargo-allow adopt --format json` |
| Setup diagnostics | `cargo-allow.doctor.v1` | `cargo-allow doctor --format json` |
| Audit/check/diff report | `cargo-allow.report.v1` | `cargo-allow audit --format json`, `cargo-allow check --format json`, `cargo-allow diff --format json` |
| Evaluation artifact-set manifest | `cargo-allow.evaluation-artifact-set.v1` | `cargo-allow audit --artifact-dir <dir> --emit <formats>`, `cargo-allow check --artifact-dir <dir> --emit <formats>`, `cargo-allow diff --base <rev> --artifact-dir <dir> --emit <formats>` |
| Check/diff receipt | `cargo-allow.receipt.v1` | `cargo-allow check --receipt <path>`, `cargo-allow diff --receipt <path>` |
| Single-entry explanation | `cargo-allow.explain.v1` | `cargo-allow explain <id> --format json` |
| Unreceipted finding explanation | `cargo-allow.why.v1` | `cargo-allow why --kind <kind> --path <path> --line <line> --format json` |
| Add-finding plan | `cargo-allow.add-finding-plan.v1` | `cargo-allow why --kind <kind> --path <path> --line <line> --plan <path>` |
| Add plan application receipt | `cargo-allow.add-plan-application.v1` | `cargo-allow add --from-plan <path> --owner <owner> --reason <reason> --update` |
| Filtered ledger list | `cargo-allow.list.v1` | `cargo-allow list --format json` |
| Stale prune preview/result | `cargo-allow.prune.v1` | `cargo-allow prune --stale --format json` |
| Advisory drift refresh receipt | `cargo-allow.refresh.v1` | `cargo-allow refresh --allow-id <id> --format json` |
| Baseline proposal summary | `cargo-allow.propose.v1` | `cargo-allow propose --summary-format json --summary-output <path>` |
| Add summary | `cargo-allow.add.v1` | `cargo-allow add --summary-format json --summary-output <path>`; a broad `--glob` run marks the route with a null `selected_finding` and carries its ratchet floor as `allow_entry.occurrence_limit` |
| Legacy migration summary | `cargo-allow.migrate.v1` | `cargo-allow migrate --summary-format json --summary-output <path>` |
| Spec-system graph report | `cargo-allow.spec-system.v1` | `cargo-allow check --profile spec-system --format json`, `cargo-allow audit --profile spec-system --format json`, `cargo-allow worklist --profile spec-system --format json`, `cargo-allow doctor --profile spec-system --format json`, `cargo-allow explain <artifact-id> --profile spec-system --format json` |
| Agent worklist | `cargo-allow.worklist.v1` | `cargo-allow worklist --format json` |
| Lifecycle cadence | `cargo-allow.cadence.v1` | `cargo-allow cadence --format json` |
| Common command summary | `cargo-allow.core-command-summary.v1` | `cargo-allow --command-summary-output <path> adopt`, `... doctor`, `... audit`, `... check`, `... diff --base <rev>`, `... init`, `... propose`, `... add ...`, `... refresh --allow-id <id>`, `... prune`, `... migrate --from <path>`, `... explain <id>`, `... why`, `... worklist` |

### Broad-scope add summary (#4604)

`add --glob --summary-format json` emits the same governed
`cargo-allow.add.v1` schema as the single-entry route; there is no second
envelope. The route is marked inside the governed shape: `selected_finding`
(top level and in `summary`) is `null`, `allow_entry.glob` carries the
`--glob`, and `allow_entry.occurrence_limit` carries the ratchet floor
pinned to the current in-scope count (#2056). There is no `action` field:
the mutation receipt's own `result` is the single source of write posture
(`"stdout"` when nothing was persisted, always under `--dry-run`), and the
candidate/dry-run distinctions ride `options` (`policy_output`, `force`)
plus the receipt's `next_commands`. Consumers must not branch on absent
keys; branch on the receipt's `result` and the null `selected_finding`.

## Common command summary

`--command-summary-output <path>` writes a compact, versioned projection of the
command's outcome as a sidecar file, in addition to — never instead of — the
command's own artifact above. It answers one fixed set of operator questions:
result, reason, exact source subject, coverage, one primary next action, write
posture, next proof boundary, and what remains unproven.

The same projection is what the human output renders as its opening
`Outcome` / `Why` / `Subject` / `Coverage` / `Next` / `Writes` / `Then` /
`Not proven` block, so automation never has to parse human prose to decide
whether a command passed or what to run next. The documented exception is
`add` and `propose`: their stdout carries the candidate policy artifact
first, and the summary block renders on **stderr** after it (each prints a
terminal-only note so interactive users do not miss it); read the sidecar or
stderr for those two commands. The block's first line is
labelled `Outcome` — not `Result` — so that a report tail which prints the
enforcement gate verdict (for example `Result: passed (enforcing)`) can never
be mistaken for a second, contradictory statement of the summary's `result_class`
(#4393). Only the detailed report uses the `Result` label.

On human stdout, an enforcing `check` leads with the gate verdict (#4477).
For example, `Outcome: passed — advisory findings remain` accompanies a
passing report whose summary still has `result_class: "findings"` and
`posture: "advisory"`. Read the detailed report's `failed` field for the gate
decision. A complete filesystem fallback can pass the check while the
summary still marks coverage as partial. In that case the opening reads
`Outcome: passed — review limited coverage`. Saved human reports
(`--output`) keep the class-first opening.

Consumers should rely on these properties:

- `result_class` and `posture` are the load-bearing discriminators. Human text
  is presentation and is never the machine discriminator.
- Partial, stale, unsupported, malformed, unprobed, cancelled, and
  instrument-failure states cannot render as a satisfied result.
- `primary_action` is present only when one deterministic safe action exists.
  Where repository judgment is required, a `decision` action is emitted rather
  than a guessed command.
- For an `audit` or `check` follow-up, use the structured `program` and
  `args` together. A worklist preserves the policy override, kind filter and
  inclusion of untracked files. Without a ledger, a complete audit suggests
  `adopt` and omits `next_proof`. A complete audit with a usable canonical ledger
  suggests a full no-new check across kinds with the same policy and
  inventory selection.
  A compatibility audit keeps its legacy kind and resolves an explicit
  relative policy against the original working directory. The coverage
  diagnostic accepts the policy override but has no untracked-file switch.
  When the Git index or a legacy ledger needs review, expect a `decision`
  in place of any worklist or doctor command that would read other inputs.
  A canonical ledger beneath the selected root can appear as a relative
  `--config` path even when the original invocation used an absolute path.
  Resolve it against the accompanying `--root`.
  If an audit cannot represent the root or policy path as UTF-8, it returns
  a `decision` without a proof command, even when `posture` is `satisfied`.
  An invalid federation registry or a blocking divergence requires a
  decision about the registered ledgers. Even if every finding matches,
  the audit summary stays advisory and omits `next_proof`. Check the
  enforcing result before acting on the counts.
- For a completed `diff`, inspect `next_proof.kind`. A `decision` asks you
  to verify the checkout and its registry before running the gate. This
  applies when worktree discovery failed or the comparison used two
  revisions without an explicit policy. For a `command`, pass the supplied
  arguments unchanged. Do not turn a fallback path into an override.
- Human guidance in emitted Markdown and HTML comes from the same
  evaluation. Each file's content digest covers its displayed text.
  A change in the wording of a suggested step alone leaves the semantic
  result digest and machine reports unchanged.
- `subject.repository_identity` is content-addressed and stable across
  relocated checkouts; it embeds no private absolute paths. Comparability is
  currently per command, not per repository, and is **design-pending**
  (#4393): most commands derive the digest from their own rendered detail
  (equal for re-runs of the same command on the same content, from any
  checkout location). The `doctor`, `why`, `explain` and `worklist` digests
  exclude local follow-up instructions. A checkout name can change shell
  quoting or require manual selection without changing any finding. Use the
  actual report for follow-ups and a file digest to verify its exact bytes.
  The documented non-digest identities are: `init` and
  `diff` — and the hard-error sidecars below, which hold no rendered detail
  to digest — emit the unresolved placeholder `local-repository:current`;
  successful `add` and `propose` summaries also emit
  `local-repository:current`; and `list`, `refresh`, and `prune` emit
  `local-repository:{inventory_source}`, where `{inventory_source}` is the
  run's inventory tag — one of `git_tracked`, `filesystem_include_untracked`,
  or `filesystem_fallback` — not a content digest. (`git_index_staged_candidate`
  exists in the crate-wide inventory enum for staged evaluation, but no
  command emits `local-repository:git_index_staged_candidate`: the staged
  path reports a content-digest identity instead.) Wrappers must not key one
  identity across different commands, or
  across `init`/`diff`, `add`/`propose`, `list`, `refresh`/`prune`, and the
  error path, until one content-addressed cross-command format is designed
  and emitted uniformly (#4393).
- On the source candidate, `why`, `explain` and `worklist` use the configured
  lane and lifecycle requirements for the no-new posture of a finding.
  Incomplete coverage remains blocking. A `worklist` summary covers only
  its selected rows. An optional evidence reminder and a broken local
  link can both have `status = "evidence_missing"`. Only the broken link
  fails the gate on its own. Use `item_kind` to distinguish them.
- A finding with `status = "new"` can carry an `allow_id`. When it does,
  `why` directs inspection of that entry and keeps the action read-only.
  A requested `--plan` still records its own output path.
- `operation_effects` states the operation's own read/write posture, separately
  from any paths a suggested next action may write. The inspection commands
  (`explain`, `why`, `worklist`) are read-only; `why --plan` is the one
  exception, and it names the exact candidate plan path it wrote. A `decision`
  action that directs a writing command — `why`'s add-receipt route — carries
  the writing posture and the ledger path it would write, so a
  decision to retain a new exception is never labelled `read_only` (#4393).
  The `add` template in `why` and its saved plan contains example inputs.
  It uses `--dry-run` even when the decision would change the ledger.
- Suggested scan-surface command actions name their subject root: every
  `check`, `worklist`, `doctor`, `explain`, `diff`, and root-scoped policy
  follow-up argv carries `--root <root-path>` (the prune recovery diff uses
  `git -C <root-path>`), spelled in the portable forward-slash form, so a
  wrapper can execute the suggestion from any working directory instead of
  failing config discovery with `E0002` (#4393).
- The source candidate's `adopt --command-summary-output` binds command
  actions to the inspected root, any explicit `--config`, and
  `--include-untracked` for commands that accept it. Use `program` and
  `args` directly for `command` actions. A `decision` requires user input.
  The separate `adopt --format json` plan keeps its portable root and
  action templates, which can contain placeholders such as `<finding>`.
- For the source candidate's starter policy, `adopt --strict` on a clean
  tree without a policy recommends `init --dry-run --strict` when that
  preview can create a ledger. A blocked location or a file the preview
  would keep routes the plan to `RepairPolicy` instead. The preview's
  write action retains the requested mode, root and policy path. If the
  preview would keep an existing file, the action is a `decision`.
  After a write, the suggested check selects the same policy and mode.
- On the source candidate, `propose --write` asks for review first. Its
  common summary's `next_proof` checks the written candidate under the
  inspected root, retaining `--include-untracked` when requested. If the
  root cannot be expressed as UTF-8, select it manually. The proposal
  summary's worklist commands use the same saved policy. An unsaved
  preview has counts but no worklist commands for the proposed entries.
- On the source candidate, `worklist`, `explain` and `why` carry the
  selected repository, policy and inventory into detailed proof commands.
  `why` exposes the argument vectors in `next.proof_plans`. A path inside
  the repository may appear relative to `--root`. Preserve a joined option
  such as `--config=-team.toml` and the `--` separator before an entry ID.
  Use the program and arguments directly. Display text targets POSIX
  shells on Unix and `cmd.exe` on Windows. Control characters, and on
  Windows also `%`, `!` or embedded double quotes, prevent a pasteable
  command. In those cases `why` shows the arguments separately.
  Refresh previews require location drift. A due review date by itself
  requires a policy decision.
- A summary-supported command that exits on a hard error still writes the
  configured sidecar, classified by its typed error and any observed input
  conflict (`result_class` of `malformed_input`, `stale_input`, `unsupported`
  or `instrument_failure`, posture `blocking`, with the `E000x` code in
  `reason.code`), so failure is
  machine-readable without parsing stderr (#4393). When the root or the
  sidecar path itself cannot be resolved or written, the error-sidecar write
  is skipped and the command's own stderr remains the authoritative failure
  channel.
- A relative `<path>` resolves against the process working directory — the same
  base as `--output` on the working-directory commands (`adopt --output` and
  `migrate --out` resolve against the source-tree root instead) — on every
  command that accepts the flag. A resolved path
  outside the source-tree root is rejected with `E0002_INVALID_CONFIG` rather
  than silently relocated into the scanned tree.

The supported command set is one authoritative list — the source-exception
`adopt`, `doctor`, `audit`, `check`, `diff`, `init`, `propose`, `add`,
`refresh`, `prune`, `migrate`, `explain`, `why`, and `worklist` commands. The
`--help` flag text, the rejection message emitted for any other subcommand,
and this table carry the same set (#4393); a command outside the set rejects
`--command-summary-output` rather than silently ignoring it.

Note the distinct names: the global `--command-summary-output` writes this
projection, while `add`, `propose`, and `migrate` each own a separate
per-command `--summary-output` carrying their own mutation summary.

## Federation and movement contracts

Federation and movement are additive contract surfaces within existing v1
artifacts. They do not introduce a separate schema ID or change the
source-tree scan claim boundary. Optional federation fields are emitted only
when the selected command has federation observations; absence means the field
was not emitted, not that the observed count was zero.

### Federation

When `.allow/config.toml` declares a federation registry, the optional
[`doctor.schema.json`](doctor.schema.json) `federation` object reports whether
the registry was found and valid, its configured ledgers, and their roles,
modes, dialects, and priorities. Check and related receipts use the optional
[`receipt.schema.json`](receipt.schema.json) `federation` object to preserve the
federation version, applied precedence, ledger contributors, and
`divergence_summary` records.

Federation drift is intentionally split by enforcement posture:

- `mirror_divergence` and `mirror_stale` are advisory observations during an
  active drain window. Receipt counts are emitted at
  `advisory.mirror_divergence`. The
  [`worklist.schema.json`](worklist.schema.json) routing signal preserves the
  same advisory vocabulary when that command path emits it.
- `drain_expired` is blocking. The CLI writes `counts.blocking_divergence`
  when non-zero and excludes it from `advisory.review_items`. The schema
  still accepts the previously documented `advisory.blocking_divergence`
  for compatibility. Do not sum the two fields.
- `check --deny mirror_divergence` can escalate advisory mirror drift to
  a failed check. Choose a field present in the receipt's `advisory`
  object for the same inputs. Optional fields such as
  `advisory.mirror_divergence` and `advisory.occurrence_headroom` appear
  only when non-zero. The latter counts entries with unused capacity,
  distinct from a finding that exceeds its limit.

Each `doctor` divergence names its contributors in `ledger_ids`. A receipt's
`canonical_fingerprint` and `mirror_fingerprint` can be null when no content
comparison was made, for example after a drain window expired.

Consumers should preserve the ledger contributor identity and recommended
action from `divergence_summary` rather than inferring federation posture from
an aggregate count alone.

### Movement and posture

Diff reports expose movement and posture as separate dimensions. The `diff`
object contains `movement` counts for `introduced`, `retained`, and `removed`
rows, plus `posture_delta` counts for `improved`, `worsened`,
`review_required`, and `unchanged` rows. Each finding-change and policy-change
row carries the same dimensions alongside the legacy `change` or severity
fields and the `changed_in_diff` navigation flag.

Consumers should route review decisions from `movement` and `posture_delta`;
the legacy fields remain part of the additive v1 compatibility surface. The
movement dimensions describe posture classification and do not claim compiled,
runtime, reachability, or semantic analysis.

## Release-control contract

| Artifact | Schema ID | Producer |
|---|---|---|
| Current topology-derived release payload and execution envelope | `cargo-allow.release-manifest.v2` | release workflow / topology receipt / typed `allow-report` contract |
| [Topology candidate receipt](topology-publish-receipt.schema.json) | `cargo-allow.topology-publish-receipt.v1` | `scripts/release-topology-publisher.py` |
| [Shared package candidate receipt](shared-package-candidate.v1.schema.json) | `cargo-allow.shared-package-candidate.v1` | package-only evidence from `scripts/release-topology-publisher.py --mode shared --package-only` |
| [Allow-files Changie package admission](allow-files-changie-package-admission.schema.json) | `cargo-allow.allow-files-changie-package-admission.v1` | internal test record for the `allow-files` `changie` feature closure and API surface, built by `allow_files_changie_admission_tests::admission_record` |
| [Mixed-version package candidate](package-candidate-v2.schema.json) | `cargo-allow.package-candidate.v2` | internal package identity and manifest expectations from `scripts/exact-candidate-package-candidate.py` |
| [Isolated local-registry install receipt](isolated-install-receipt-v2.schema.json) | `cargo-allow.isolated-install.v2` | internal evidence of the exact candidate install and graph comparison from `scripts/exact-candidate-isolated-install.py` |
| [Exact candidate qualification receipt](exact-candidate-receipt-v2.schema.json) | `cargo-allow.exact-candidate.v2` | internal evidence binding the package candidate and isolated install to the installed-binary journey, assembled by `scripts/exact-candidate-qualification.sh` |
| [RC publication incident reconciliation](rc-publication-incident-v1.schema.json) | `cargo-allow.rc-publication-incident.v1` | retained evidence record (`docs/release/evidence/`), typed `allow-report` contract (#3759) |
| [Candidate preparation result](candidate-preparation-plan-v1.schema.json) | `cargo-allow.candidate-preparation-result.v1` (embedding `cargo-allow.candidate-preparation-plan.v1`) | hidden `cargo-allow prep-candidate plan` projection, typed `allow-report` contract (#3831) |
| [Candidate preparation receipt](candidate-preparation-receipt-v1.schema.json) | `cargo-allow.candidate-preparation-receipt.v1` | hidden `cargo-allow prep-candidate apply --final-receipt`, typed `allow-report` contract (#3834) |
| [Final package-docs receipt](final-package-docs.v1.schema.json) | `cargo-allow.final-package-docs.v1` | `scripts/final-package-docs.py` (#3773) |
| [Release authorization custody](cargo-allow.release-authorization-custody.v1.schema.json) | `cargo-allow.release-authorization-custody.v1` | typed `allow-report` custody model, selection payload, and canonical renderers (#3927) |
| [Release operation lease](cargo-allow.release-operation-lease.v1.schema.json) | `cargo-allow.release-operation-lease.v1` | typed `allow-report` one-operation lease model and canonical renderer (#3925) |
| [Final tag transaction](cargo-allow.final-tag-transaction.v1.schema.json) | `cargo-allow.final-tag-transaction.v1` | typed `allow-report` exactly-once tag transaction model and canonical renderer (#3930) |
| [Publication journal](cargo-allow.publication-journal.v1.schema.json) | `cargo-allow.publication-journal.v1` | typed `allow-report` append-only publication journal model and canonical renderer (#3921) |
| [Publication checkpoint](cargo-allow.publication-checkpoint.v1.schema.json) | `cargo-allow.publication-checkpoint.v1` | typed `allow-report` remote publication checkpoint model and readback classifier (#3922) |
| [Publication recovery](cargo-allow.publication-recovery.v1.schema.json) | `cargo-allow.publication-recovery.v1` | typed `allow-report` unknown-upload recovery decision model and renderer (#3924) |
| [Crates.io trusted publishing receipt](cargo-allow.crates-io-trusted-publishing-receipt.v1.schema.json) | `cargo-allow.crates-io-trusted-publishing-receipt.v1` | typed `allow-report` publication authentication posture contract (#2282, #2496) |
| [Crates.io first-publication bootstrap receipt](cargo-allow.crates-io-first-publication-bootstrap-receipt.v1.schema.json) | `cargo-allow.crates-io-first-publication-bootstrap-receipt.v1` | typed `allow-report` shared-substrate bootstrap evidence contract (#3145, #2496) |
| [Crates.io registry install journey receipt](cargo-allow.crates-io-registry-install-journey-receipt.v1.schema.json) | `cargo-allow.crates-io-registry-install-journey-receipt.v1` | typed `allow-report` registry-installed journey contract (#2496) |

The historical `ReleaseManifestV1` scaffold (hard-coded publish order, mandatory
OIDC authentication) was retired with its schema: no release ever attached a V1
manifest, the release workflow emits only `ReleaseManifestV2`, and the retired
scaffold's authentication law contradicted the shipped token-backed mechanism.
The current V2 shape is defined by
[release-manifest-v2.schema.json](release-manifest-v2.schema.json).

## Pull request evidence

The [GitHub PR check projection](github-pr-check-v1.schema.json)
(`cargo-allow.github-pr-check.v1`) comes from
`allow_report::project_github_pr_check`. It describes one diff evaluation at
a specific commit. This advisory record grants no merge or release authority.

## Self-description contract (not a governed artifact)

| Self-description | Schema ID | Producer |
|---|---|---|
| Tool identity | `cargo-allow.tool-identity.v1` | `cargo-allow tool identity --format json` |
| [Provider descriptor](cargo-allow-provider-contract-v1.schema.json) | `proof.cargo-allow-provider-contract.v1` | `cargo-allow capabilities --provider-contract --format json` |
| [Sensor capabilities](sensor-capabilities.schema.json) | `cargo-allow.sensor-capabilities.v1` | `cargo-allow capabilities --format json` |
| [CLI reference](cargo-allow.cli-reference.v1.schema.json) | `cargo-allow.cli-reference.v1` | `cargo-allow reference --format json` |

In the CLI reference, the candidate's `command_groups` index lists public
commands by purpose and maturity. The recursive `commands` tree lists options.
An argument's `long_aliases` lists public alternatives to its `long` name,
such as `out` for `migrate --output`. Check `takes_values` before using
`value_names` as operands. Clap also supplies names for boolean switches.
Older v1 output can omit the index, aliases and `takes_values`. Consult that
binary's help for missing details. Use the separate `support` block for product
channels.

The tool-identity contract carries `schema_id`/`schema_version` for
self-description but is **not** a governed artifact: it omits
`claim_boundary`, `scanner_limitations`, and `inventory`. Consumers should
treat it as a build-provenance and compatibility-checking envelope, not as a
source-tree scan result.

The provider descriptor is also discovery-only, not a governed scan artifact or
an analysis receipt. Its closed v1 schema requires all eleven descriptor fields,
including the product/provider identity, read-only posture, ordered discovery
routes, and the two required capabilities. `snapshot_bound` describes the
provider contract; this command does not capture or verify a source snapshot,
select policy, execute analysis, or advertise a request/receipt endpoint.
`crates/cargo-allow/tests/provider_descriptor.rs` validates real command stdout
with the Rust JSON Schema validator, rejects mutated output, and checks that
catalog options fail without overwriting output. The existing sensor catalog
remains a separate contract. Installed-provider negotiation and analysis remain
under #2567/#3602; descriptor conformance alone does not prove interoperability.

The sensor capabilities catalog
([sensor-capabilities.schema.json](sensor-capabilities.schema.json)) is
published as a self-description schema on the tool-identity precedent
(#4627), not a governed artifact: the payload is discovery metadata about
which sensors the binary advertises, not a scan result. It deviates from the
governed artifact envelope by design. The identity root key is `schema`
(holding `cargo-allow.sensor-capabilities.v1`), not `schema_id` plus
`schema_version`; `claim_boundary` is a single boundary sentence string, not
the governed claim-boundary flag array; and there is no `tool`, `command`, or
`inventory` root. Consumers must select this contract by its `schema` value
and must not treat catalog rows as findings, inventory, or any positive
detection claim.

## Supporting harness receipts (not governed artifacts)

| Receipt | Schema ID | Producer |
|---|---|---|
| Operator latency | `cargo-allow.operator-latency.v4` | `scripts/perf-budget-smoke.sh` |
| Redacted support bundle | `cargo-allow.support-bundle.v2` | `cargo-allow doctor --support-bundle <path>` |
| Extraction cutover evidence manifest | `cargo-allow.extraction-cutover-evidence.v2` | `scripts/extraction-cutover-status.sh` / `cargo-allow extraction-parity --cutover-evidence` |
| Extraction cutover ownership receipt | `cargo-allow.extraction-cutover-ownership.v1` | `scripts/extraction-cutover-status.sh` |
| Extraction cutover build/package receipt | `cargo-allow.extraction-cutover-build-package.v1` | independent package/build harness consumed by `cargo-allow extraction-parity --cutover-evidence` |
| Merge-group subject/result receipt | `cargo-allow.merge-group-subject.v1` / `cargo-allow.merge-group-result.v1` | `scripts/merge-group-subject.py` |

The operator-latency receipt binds end-to-end wall-clock observations to the
tested binary, host, repository fixture, ordered command arguments, output
digests, semantic artifact checks, per-sample artifact and semantic-artifact
byte sizes, and the
#4366 agent-loop composite (per-step rows plus a derived composite total and
a paired `hooks run` overhead difference). It is a hosted
performance-regression signal, not a source-tree scan artifact and not a
promise about every machine or repository. It is intentionally not included
in the Rust producer's `ARTIFACT_CONTRACTS` or the source-tree support matrix.

The support bundle is a local troubleshooting contract rather than a governed
source-tree scan artifact. It carries an explicit redaction boundary and
metadata-only inventory counts, but does not use the governed artifact
inventory shape or claim release/readiness proof. It is intentionally not
included in the Rust producer's `ARTIFACT_CONTRACTS` or source-tree support
matrix.

The three extraction-cutover schemas are closed, stage-specific evidence-input
contracts. They are validated by the extraction-parity adapter but are not
ordinary cargo-allow source-scan artifacts and therefore are not part of
`allow-report::ARTIFACT_CONTRACTS`. Their exact-source and digest checks do not
promote policy, authorize publication, or establish release readiness.

The merge-group receipt schema is a script-emitted supporting contract for the
actual merge-group subject and required-result observations produced by
`scripts/merge-group-subject.py`. It binds the observed G, its base, tree,
parents, run identity and the mandatory producer results. It is not a CLI
artifact renderer, is not part of `allow-report::ARTIFACT_CONTRACTS`, and grants
no merge, queue, or release authority.

## Files

- [core-adoption-plan.schema.json](core-adoption-plan.schema.json)
- [doctor.schema.json](doctor.schema.json)
- [support-bundle.schema.json](support-bundle.schema.json) (redacted troubleshooting contract; not a governed source-tree artifact)
- [report.schema.json](report.schema.json)
- [receipt.schema.json](receipt.schema.json)
- [explain.schema.json](explain.schema.json)
- [why.schema.json](why.schema.json)
- [add-finding-plan.schema.json](add-finding-plan.schema.json)
- [add-plan-application.schema.json](add-plan-application.schema.json)
- [list.schema.json](list.schema.json)
- [prune.schema.json](prune.schema.json)
- [refresh.schema.json](refresh.schema.json)
- [propose.schema.json](propose.schema.json)
- [add.schema.json](add.schema.json), [propose.schema.json](propose.schema.json), [refresh.schema.json](refresh.schema.json), [prune.schema.json](prune.schema.json), and [migrate.schema.json](migrate.schema.json) embed the shared `mutation_receipt`
  fragment (`cargo-allow.mutation-receipt.v1`): a provenance envelope
  (`operation`, `tool_version`, `repo_root`, `config_source`, `ledger_ids`,
  `changed_allow_ids`, `before_fingerprints`, `after_fingerprints`, `result`,
  `next_commands`, `claim_boundary`) per CARGO-ALLOW-SPEC-0008 "Mutation
  Receipt Envelope" (GOAL-0004 PR 5). Migration-specific counts, queues, and
  closeout semantics remain in the command-specific summary and closeout
  fields.
- [migrate.schema.json](migrate.schema.json)
- [spec-system.schema.json](spec-system.schema.json)
- [worklist.schema.json](worklist.schema.json)
- [index-checksum-control-v1.schema.json](index-checksum-control-v1.schema.json) supporting isolated-registry checksum-control diagnostics (not a governed source-tree artifact or publication authorization)
- [cargo-allow.worklist-page-coverage.v1.schema.json](cargo-allow.worklist-page-coverage.v1.schema.json) supporting operator qualification companion binding all bounded pages to the complete unfiltered population (not a governed source-tree artifact)
- [cadence.schema.json](cadence.schema.json)
- [evaluation-artifact-set.schema.json](evaluation-artifact-set.schema.json) the multi-artifact manifest that `check`/`diff`/`audit` write into `--artifact-dir` (per-file render status, the required `validation_result` verdict, plus, for non-Complete sets, the recorded `validation_gaps`)
- [tool-identity.schema.json](tool-identity.schema.json) self-description contract (not a governed artifact)
- [sensor-capabilities.schema.json](sensor-capabilities.schema.json) self-description contract for the `cargo-allow capabilities --format json` sensor catalog (not a governed artifact)
- [operator-latency.schema.json](operator-latency.schema.json) v1, [operator-latency.v2.schema.json](operator-latency.v2.schema.json) v2, and [operator-latency.v3.schema.json](operator-latency.v3.schema.json) v3 historical compatibility schemas; [operator-latency.v4.schema.json](operator-latency.v4.schema.json) current hosted performance receipt (not governed artifacts)
- [extraction-cutover-evidence.schema.json](extraction-cutover-evidence.schema.json), [extraction-cutover-ownership.schema.json](extraction-cutover-ownership.schema.json), and [extraction-cutover-build-package.schema.json](extraction-cutover-build-package.schema.json) supporting cutover evidence-input contracts (not governed source-tree artifacts)
- [merge-group-receipt-v1.schema.json](merge-group-receipt-v1.schema.json) supporting merge-group subject/result receipt emitted by `scripts/merge-group-subject.py` (not a governed source-tree artifact)
- [release-manifest-v2.schema.json](release-manifest-v2.schema.json) topology-derived release contract (contract-only; not a publication authorization)
- [cargo-allow.release-authorization-custody.v1.schema.json](cargo-allow.release-authorization-custody.v1.schema.json) operator-side authorization custody, consumption, and selection-payload contract (model-only; not a mint or execution authority)
- [cargo-allow.release-operation-lease.v1.schema.json](cargo-allow.release-operation-lease.v1.schema.json) durable one-operation lease contract (serialization-only; not an operation authorization)
- [cargo-allow.final-tag-transaction.v1.schema.json](cargo-allow.final-tag-transaction.v1.schema.json) exactly-once annotated tag transaction contract (consistency-only; not a tag creation or push authority)
- [cargo-allow.publication-journal.v1.schema.json](cargo-allow.publication-journal.v1.schema.json) append-only publication journal contract (history-only; not an upload or observation authority)
- [cargo-allow.publication-checkpoint.v1.schema.json](cargo-allow.publication-checkpoint.v1.schema.json) remote
  publication checkpoint contract (durability-only; not an upload, observation,
  or publication authority)
- [cargo-allow.github-release-journal.v1.schema.json](cargo-allow.github-release-journal.v1.schema.json)
  GitHub Release transaction journal contract (history-only; not a release
  creation, mutation, or publication authority)
- [cargo-allow.github-release-checkpoint.v1.schema.json](cargo-allow.github-release-checkpoint.v1.schema.json)
  GitHub Release remote checkpoint contract (durability-only; not a release
  mutation or observation authority)
- [cargo-allow.publication-recovery.v1.schema.json](cargo-allow.publication-recovery.v1.schema.json) unknown-upload recovery disposition contract (decision-only; not an upload, observation, or recovery authorization)
- [common.v1.json](common.v1.json) shared source-tree fragments used as the
  tested vocabulary source for future schema consolidation. Artifact schemas
  remain self-contained for consumer portability. The shared catalog includes
  source-tree inventory, governed source-exception kind and match-status
  vocabularies, structural identity, selector, allow-entry shapes, source
  finding rows, stale-prune rows, evidence-prefix vocabularies, evidence and
  link diagnostic row shapes used by `explain` and `worklist`, worklist filters and
  work-item rows, report inventory, summary, trend, audit remediation, finding,
  and outcome rows, receipt count rows, the diff posture object, diff-summary, finding-change,
  policy-change, selector-identity, selector-precision, exception-identity,
  scope-change, occurrence-limit, lifecycle, evidence-change, metadata-change,
  requirement-change, and policy-status fragments used by `diff`.

## Contract Status

The `*.v1` schema IDs are the current machine-readable contract names. They are
intended for CI, review automation, and agent routing that need stable artifact
identity and source-tree claim-boundary fields.

## Add summary error behavior

`cargo-allow.add.v1` is a success artifact. `cargo-allow add --summary-format
json --summary-output <path>` writes that artifact only after finding selection,
policy validation, evidence validation, and the requested policy mutation or
candidate write have succeeded.

If `add` fails at any earlier step, it exits non-zero and does not create or
replace the requested `--summary-output` file. JSON mode does not emit an error
envelope on stdout or stderr; consumers should use the process exit status and
the CLI error text for failure handling. If the output path already contained
an artifact from an earlier run, a failed invocation leaves that file untouched.

This is intentionally different from `cargo-allow.receipt.v1`, whose check and
diff receipt contract includes an explicit `status = "error"` path. Do not
parse a missing or pre-existing add summary as evidence that the current `add`
invocation succeeded; pair the artifact with its process result.

Consumers may rely on these common root fields across all current cargo-allow
JSON artifacts:

- `schema_version`
- `schema_id`
- `tool`
- `command`
- `claim_boundary`
- `scanner_limitations`
- `inventory.scope`
- `inventory.scanner`
- `inventory.source`

When available, artifacts also include `inventory.root` and
`inventory.files_scanned`. Those values describe the local source-tree scan that
produced the artifact; `root` may be an absolute local path and should not be
treated as portable identity.

Artifact-specific fields such as `diff`, `summary`, `allow_entries`,
`work_items`, `stale_entries`, `allow_entry`, and evidence diagnostics are
covered by their individual schema files. Consumers should branch on
`schema_id`, not on command-line spelling or filenames.

The cargo-allow contract suite also validates the checked-in producer samples
against every governed schema with the Rust `jsonschema` validator. This proves
the sample/rendering fixtures conform to the published shapes; it does not
claim that every runtime branch or arbitrary consumer payload has been
exhaustively exercised.
The `cargo-allow.add-finding-plan.v1` artifact binds an operator-reviewed add
plan to repository, inventory, policy, finding, and source-file identities. Its
`proof_plans` carry authoritative program plus ordered argv; consumers must not
shell-split or reconstruct those arguments from human text. The artifact plans
a later mutation and does not itself write policy or execute proof commands.
Its `required_fields` are derived from the active policy requirements;
`review_after_or_expires` means the later reviewed decision must supply at
least one of those lifecycle fields, and `evidence` appears only when the
active policy or finding kind requires it.
The `cargo-allow.add-plan-application.v1` artifact is the receipt emitted after
`add --from-plan` verifies an add-finding plan against a fresh scan and applies
it. Unlike the plan, this receipt records a mutation that already happened: it
binds `plan_digest`, `finding_digest`, `repository_identity`, the
`policy_before_digest`/`policy_after_digest` pair, `added_allow_id`, and the
`target_ledger` it replaced. It does not claim `policy_not_mutated`. The
`changed_region` object records the exact bounded byte region of the postimage
the application changed: because the append route preserves every preimage
byte, `byte_start` equals the preimage byte length and `byte_end` equals the
postimage byte length, so a reviewer can confirm the mutation was bounded
without recomputing the diff. The
`targeted_recheck` field records the bounded post-write finding check: it may be
`matched`, `still_new`, `no_outcome`, or `unexpected:<status>` when that check
runs, while a renderer-only receipt may report `not_executed`.
`full_check_argv` carries the authoritative program-plus-argv the operator must
run to confirm the full-repository posture; the targeted check is never a
substitute for that full check.

The applier checks the v1 envelope, including the JSON types of display
fields. Applying a plan requires a matching live finding and the operator’s
approval fields. Producers still need to validate the full document against
the schema. The applier never executes the contents of `proof_plans`.

If the plan no longer matches the live inputs, the CLI refuses the
application before writing a new receipt. A requested command summary
can report [`stale_input` with `E0001_USAGE`](../error-codes.md#rejected-add-plans).
Keep the command summary and application receipt at distinct paths.

Source location fields such as `span.line`, `span.column`, `line_hint`, and
`column_hint` are review and navigation hints. They are one-based source
positions; when cargo-allow can derive a column from source text, the column is
a character position in the line rather than a byte offset. Consumers must not
use those fields as durable identity.

Every `report.schema.json` `$defs` fragment is mirrored in
`common.v1.json` and covered by shared compatibility tests. Future report
fragments should be added to both files together so audit, check, and diff
consumers do not lose the shared contract catalog.

The report schema's `allOf` conditional describes that a `diff` field belongs
to `command = "diff"`, but validators that do not enforce conditional JSON
Schema keywords may not apply that constraint. The Rust report renderer is
the producer-side authority and enforces the command relationship before
emitting an artifact. Consumers that require strict rejection of mismatched
command/field combinations should use a validator with conditional-keyword
support or apply the same command check explicitly.

List artifacts currently emit a `filters` object with every known filter key,
but nested filter fields are optional in the schema so older `cargo-allow.list.v1`
artifacts and future additive filter fields can remain compatible.
List row evidence-health fields such as `broken_evidence_references` and
`weak_evidence_references` are also optional in the schema and emitted only when
non-zero so older `cargo-allow.list.v1` artifacts remain valid while current
renderers expose the per-entry evidence repair signal. The list filter object
also includes optional `broken_evidence` and `weak_evidence` booleans for saved
filtered evidence-health views.
List row metadata fields `family`, `source_package`, `review_after`, and
`expires` follow omit-when-unavailable semantics: current renderers omit them
when no value exists rather than emitting JSON `null`. The `filters` object is
different by design: its nullable fields use `null` to represent no filter.
Worklist policy metadata follows the same omission law: unavailable
`exception_kind`, `family`, `owner`, `classification`, `reason`, `created`,
`review_after`, `expires`, and `source_package` fields are omitted. Worklist
relationship fields such as `evidence_count`, `finding_index`, and `path`,
along with nullable filter fields, retain `null` when the relationship or
filter is not applicable.
Explain, add, and why current-finding metadata `family` and `source_package`
follow the same omission law; navigation fields such as `line` and `column`
retain `null` when no source span is available.
Report finding rows omit unavailable `family` and `source_package` metadata;
prune stale-entry rows omit unavailable `family` metadata. Report navigation
and identity fields such as `line` and `container` retain nullable values when
those observations are unavailable, while prune identity, ownership, scope,
and reason fields remain required.
Worklist artifacts follow the same rule: current renderers emit all known
filter keys, while the nested `filters` schema keeps those keys optional.
Non-empty worklist artifacts may also include `summary.item_kinds`, an optional
object that counts emitted work items by queue item kind so consumers can route
the queue without parsing every row. Its keys are limited to the stable
worklist item-kind vocabulary.
Worklist item fields such as `selector_precision` are optional and emitted only
for policy-backed work items where cargo-allow can score the related selector.
The score is routing metadata for narrowing and review work, not proof that the
exception is correct.
Adoption summary artifacts such as `add` and `propose` also emit all known
`options` keys today, while nested option fields remain optional in the schema
for v1 compatibility.
`propose` summary artifacts emit `unsafe_baseline_debt_entries_proposed` today,
while that summary field remains optional in the schema so older
`cargo-allow.propose.v1` artifacts without the unsafe-specific count remain
valid.
When proposal generation creates temporary baseline debt, current `propose`
JSON artifacts may also include an optional `follow_up_queues` array with stable
`signal` names, human `label` strings, machine `route_kind` values, stable
worklist `item_kind` names, optional `worklist_filter` values, routed `count`
values, and exact `cargo-allow worklist ... --format json` commands. These
queues point generated baseline debt at the existing baseline-debt and weak
unsafe-evidence worklist routes; they do not convert generated debt into
approval.

For the current source candidate, `propose --write` scopes the queue
commands and `mutation_receipt.next_commands` to the written candidate,
the inspected root and the requested untracked-file setting. The input
policy can differ from the output. A stdout preview has no saved candidate.
In that case, or when a path cannot be represented safely for the shell,
the CLI omits `follow_up_queues` and returns an empty `next_commands` array.
Read the summary counts in either case. Earlier producers can emit command
templates without a root or policy. For programmatic execution, prefer
`next_proof.args` on a `command` in the [common command summary](#common-command-summary).

`migrate` summary artifacts always include `summary.lint_exception_entries`.
The schema requires this renderer-emitted count. Those artifacts may also include
`summary.evidence_entries`, `summary.entries_with_links`, `summary.link_entries`,
`summary.broken_evidence_links`, `summary.weak_evidence_references`,
`summary.unsafe_broken_evidence_links`, and
`summary.unsafe_weak_evidence_references` as optional migration-health counts.
The current renderer emits the lint count, emits `evidence_entries` as the total
number of `evidence` values carried into the migrated canonical policy, emits
link counts for canonical traceability links carried into the migrated policy,
emits broken local evidence links only when migrated references point to
missing or invalid local paths, emits weak evidence references only when legacy
conversion preserved unstructured or unknown-prefix evidence, and emits the
unsafe-specific evidence-health counts only when those references belong to
migrated unsafe entries. When those
baseline-debt counts are non-zero, current `migrate` JSON artifacts may include
an optional `follow_up_queues` array with stable migration `signal` names, human
`label` strings, machine `route_kind` values, stable worklist `item_kind` names,
counts, and exact `cargo-allow worklist ... --format json` commands. Current
migration follow-up queues use `route_kind = "worklist_item_kind"` for
`baseline_debt`.
When evidence-health counts are non-zero, current `migrate` JSON artifacts may
also include an optional `evidence_repair_queues` array with stable
evidence-health `signal` names, human `label` strings, machine `route_kind`
values, stable worklist `item_kind` names, total and unsafe-specific counts,
and the exact `cargo-allow worklist --item-kind ... --format json` command for
each repair queue. When `unsafe_count` is non-zero, queue rows may also include
an `unsafe_command` with the corresponding `--kind unsafe` worklist route.
Current migration repair queues use `route_kind = "worklist_item_kind"`.
In the source candidate, rendered worklist and closeout commands include
`--config` for the output ledger and `--root` when the source root is known.
The no-new suggestion writes to stdout. A consumer replaying an older
summary should check `output.path` and `inventory.root` before selecting
a ledger.

The shared report schema is emitted by `audit`, `check`, and `diff`, but the
top-level `diff` posture extension is valid only on reports whose
`command = "diff"`. Audit and check reports use the same base schema without
the PR-posture extension.
The spec-system profile emits its own `cargo-allow.spec-system.v1` graph report
schema instead of the source-exception `report` schema. Its inventory scanner
is `source_tree_graph`, its claim boundary includes
`source_tree_graph_validation`, and its scanner limitations include
`proof_commands_not_executed`; this profile records structural relationships in
the source tree and does not execute proof commands or external services. When
produced by `worklist --profile spec-system`, the same schema carries graph
repair items for missing nodes, broken links, missing closeouts, and missing
claim-to-proof commands. When produced by `doctor --profile spec-system`, it
also carries setup readiness for profile config, artifact roots, the artifact
ledger, support tiers, active goals, and templates. The root `mode` field
comes from `.allow/profiles/spec-system.toml`, legacy `policy/spec-system.toml`,
or the built-in advisory default. Advisory
findings keep `status = "passed"` and `failed = false`; shadow findings set
`status = "failed"` and `failed = true` so CI and agents can see failure posture
without making this profile part of default cargo-allow behavior.
Blocking mode uses the same artifact posture fields and only fails commands for
findings with `blocking_eligible = true`. The initial blocking-eligible classes
are objective structural failures such as malformed explicit profile config,
missing or invalid doc-artifact ledgers, duplicate artifact IDs, invalid
artifact kinds or statuses, missing registered files, missing declared IDs, and
unknown link targets. Current producers include optional summary counts that
separate blocking-eligible and advisory findings and work items so reviewers can
scan the safe structural subset without losing lifecycle context. Work items
also include optional `blocking_eligible` and `blocking_reason` fields so agents
can route objective repairs separately from judgment-heavy lifecycle checks,
which remain advisory.

With `diff --require-change-note --format json`, the detailed report
includes `diff.missing_change_notes` (#4221). Each row gives the `allow_id`,
`change_kind`, `severity` (`review` or `fail`), `before_fingerprint` and
`after_fingerprint` needed for a matching note. A fingerprint is `null`
when that side has no entry. An empty array means the check found no
outstanding notes. When the check was disabled, or when reading an older
report, the field is absent. Always inspect the overall result too, since
other checks can still fail. Strict v1 consumers should update their pinned
report schema before enabling this option.

For a complete comparison with outstanding notes, the command summary
uses reason code `diff.missing_change_notes`. Its read-only follow-up
keeps `--require-change-note` and any custom `--revisions-dir`. Use the
detailed JSON report for the individual transitions. The receipt and
`--emit json` artifact do not contain the detailed `diff` object.

Diff reports may include optional `diff.summary.broken_evidence_links`,
`diff.summary.missing_evidence`, and `diff.summary.weak_evidence_references`
when the compared head policy has evidence-health signals. These duplicate the
base report evidence-health counts inside the PR-posture summary so JSON diff
consumers do not need to join across artifact sections to explain why the net
posture worsened.
Diff reports may include optional structural posture counts such as
`diff.summary.scope_broadened`, `diff.summary.scope_changed`,
`diff.summary.scope_narrowed`, `diff.summary.selector_changed`,
`diff.summary.selector_precision_decreased`, and
`diff.summary.selector_precision_increased` when the corresponding
`diff.policy_changes[].kind` rows are present. These fields summarize existing
row kinds for reviewers and automation; they do not replace row-level scope or
selector detail.
Diff reports may also include optional `diff.summary.evidence_added`,
`diff.summary.weak_evidence_added`, `diff.summary.broken_evidence_added`,
`diff.summary.evidence_removed`, severity-derived evidence-removal counts,
`diff.summary.link_added`, `diff.summary.weak_link_added`,
`diff.summary.broken_link_added`, `diff.summary.link_removed`, and
severity-derived link-removal counts when policy evidence or traceability-link
rows changed in the compared PR posture. The generic added/removed counts
summarize the corresponding `diff.policy_changes[].kind` rows; weak and broken
added counts summarize review/fail additions so consumers can flag weak or
broken evidence introductions without parsing row messages. Removal failure,
review, and improvement counts summarize the existing row severity for
evidence/link removals. The rows remain the source for severity, message, and
added/removed values.
Diff finding-change rows may include optional `diff.finding_changes[].line` and
`diff.finding_changes[].column` source locations for review/navigation only;
they are not part of stable finding identity. Rows may include optional
`diff.finding_changes[].identity` structural context showing the source-syntax
identity used by posture matching; within that object, `line_hint` and
`column_hint` remain review hints. Rows may also include optional
`diff.finding_changes[].source_package` when cargo-allow can derive package
context from source-tree `Cargo.toml` text; this is routing context, not Cargo
metadata.
Report JSON may also include an optional top-level `evidence_repair_queues`
array when audit, check, or diff reports have broken local evidence links,
missing evidence, or weak evidence references. Queue rows include a stable
`signal`, a human `label`, machine `route_kind`, a stable worklist `item_kind`
when one is available, route-specific `worklist_filter` values when applicable,
the routed `count`, and the exact `cargo-allow worklist ... --format json`
command so CI and agents can route evidence repair work without parsing human
text or shell command strings.
Audit report JSON may also include an optional top-level
`audit_remediation_roadmap` array when `command = "audit"` and the first-run
inventory has review or repair signals. Rows include a stable `signal`, human
`label`, machine `route_kind`, stable `item_kind` when one is associated with
the work, route-specific `worklist_status` or `worklist_filter` values when
applicable, the routed `count`, and an exact follow-up command such as a focused
`cargo-allow worklist ... --format json` queue or the stale-prune dry-run preview
command.

Treat `audit_remediation_roadmap` and `evidence_repair_queues` commands in
reports, receipts and SARIF as templates for the default working tree.
They do not carry the caller's root, policy override, untracked selection
or staged snapshot. For the action selected by `audit` or `check`, request
`--command-summary-output <path>` and use `primary_action` with its full
argument list. For `git_index_staged_candidate`, inspect the staged changes
in the selected repository with `git diff --cached`. A working-tree queue
can contain different files.

Report JSON may also include an optional `source_inventory` object when source
findings are present. This is the machine-readable counterpart to the audit
source-exception inventory, grouped by governed exception kind and
`kind.family`, so consumers do not need to re-aggregate the full `findings`
array to answer first-run inventory questions.
Check and diff receipts may also include the same optional `source_inventory` object
when the receipt is produced from a source-tree scan with findings. This lets
stored no-new evidence carry both the gate counts and the source-exception
inventory without requiring consumers to archive the full report artifact.
Check and diff receipts may also include an optional `evidence_repair_queues` array when
the saved no-new evidence has broken local evidence links, missing evidence, or
weak evidence references. These rows mirror report JSON queue routing, including
`signal`, `label`, machine `route_kind`, optional `item_kind`, optional
`worklist_filter`, `count`, and `command`, so CI artifacts can point directly at
the worklist command needed to repair retained evidence gaps.

Doctor JSON includes a top-level `evidence_repair_queues` array. It is empty
when setup finds no broken local links or weak references. Use `config.found`
and `config.valid` to distinguish a loaded, healthy policy from an absent
or unreadable one. Route by `signal`, `route_kind` and `item_kind` or
`worklist_filter`. Queue `command` values in doctor, report and receipt JSON
are examples for the default checkout. When replaying from another directory
or using a custom policy, pass the same `--root` and `--config` to
`cargo-allow worklist`. The source candidate's human doctor report includes
the selected paths when safe to display.

## Claim Boundary Vocabulary

Every JSON artifact includes `claim_boundary`. Every source-syntax and
policy-migration artifact also includes `scanner_limitations`. The scanner
limitation vocabulary is the execution/analyzer subset of the broader claim
boundary; `source_tree_inventory` and `source_syntax_only` are claims about the
artifact's scan surface, not limitations.

| Value | Scanner limitation? | Meaning |
|---|---:|---|
| `source_tree_inventory` | No | Artifact is scoped to the scanned source-tree inventory. |
| `source_syntax_only` | No | Findings and policy posture are based on source syntax, not compiled output. |
| `cargo_metadata_not_invoked` | Yes | Cargo metadata was not invoked to produce the scan. |
| `cargo_commands_not_invoked` | Yes | Cargo commands were not invoked to produce the scan. |
| `rustc_not_invoked` | Yes | rustc was not invoked to produce the scan. |
| `clippy_not_invoked` | Yes | Clippy was not invoked to produce the scan. |
| `build_scripts_not_executed` | Yes | build scripts were not executed. |
| `proc_macros_not_executed` | Yes | proc macros were not executed. |
| `macro_expansion_not_analyzed` | Yes | macro-expanded Rust was not analyzed. |
| `macro_token_tree_contents_not_analyzed` | Yes | macro token-tree contents were not parsed as Rust expressions. |
| `type_information_not_analyzed` | Yes | type information and trait resolution were not analyzed. |
| `mir_not_analyzed` | Yes | MIR was not analyzed. |
| `build_output_not_analyzed` | Yes | build output and compiler output were not analyzed. |
| `control_flow_not_analyzed` | Yes | control-flow analysis was not performed. |
| `data_flow_not_analyzed` | Yes | data-flow analysis was not performed. |
| `external_evidence_tools_not_invoked` | Yes | External evidence tools can be referenced by policy but were not executed by the scan. |
| `repository_code_not_executed` | Yes | Repository code was not executed by cargo-allow. |
| `source_text_in_identity_fields` | No | Identity fields (symbol, callee, container, module, macro_name, lint, and raw-text receiver_fingerprint/target_fingerprint values) carry source-derived text and are emitted in CI artifacts; set `CARGO_ALLOW_REDACT_IDENTITY=1` to redact them (structural hashes are preserved for snippet-hash-anchored (exact-occurrence) matching; source-text identity fields are cleared before matching, so structural-tier entries that pin them require an unredacted scan). |

## Contract Change Rules

Treat the JSON artifacts as producer-consumer contracts. A PR that changes an
artifact shape should name the affected producers, likely consumers, validation
commands, and compatibility story in its PR body.

Compatible `*.v1` changes include:

- adding optional fields that are safe for consumers to ignore;
- documenting a field more precisely without changing its wire shape;
- tightening renderer tests so existing fields stay stable;
- adding non-breaking examples or schema compatibility coverage.

Use extra care for any field additions because schemas enforce
`additionalProperties = false` at both the root and nested levels. Prefer
optional fields that are omitted when they have no signal, such as zero-count
summary fields, so older strict consumers are less likely to see unexpected
properties in ordinary outputs.
Conditional constraint subschemas may use `properties` only to constrain a
specific existing field, such as requiring `command = "diff"` when the report
contains a `diff` extension. Those constraint subschemas are not full object
shapes and must not reject the artifact's normal top-level fields.

Breaking changes require a new schema ID or explicit migration note. Examples
include:

- removing, renaming, or changing the type of an existing field;
- making an optional field required;
- changing the meaning of an existing status, count, or posture field;
- removing enum values or reusing an enum value for a different meaning;
- changing source-tree claim-boundary or scanner-limitation semantics.

Enum additions are reviewed contract changes even when they are additive. Update
the schema file, renderer or parser, focused schema tests, and this index
together so agent and CI consumers can adapt deliberately.

### How to resolve a schema

Start with the catalog link in the same checkout as the producer. Open that
file locally. A validator that uses a schema registry can register the file
under its exact `$id`. All current `$ref` values resolve inside their own
documents, so validation needs no network access.

Keep the payload ID, filename and schema URI separate. For example, the
provider descriptor carries `schema_id = proof.cargo-allow-provider-contract.v1`.
Its file `cargo-allow-provider-contract-v1.schema.json` has the
`$id` `https://effortlessmetrics.dev/schemas/cargo-allow/provider-contract.v1.schema.json`.
A path built from the payload ID would miss this file.

Use the first namespace for new governed CLI schemas. Preserve existing
identifiers when reorganizing files. Changing an identifier can break a
consumer's registry even if the JSON fields stay the same.

| Schema family | URI base |
|---|---|
| Governed CLI artifacts, shared fragments, provider descriptor and other default schemas | `https://effortlessmetrics.dev/schemas/cargo-allow/` |
| Release, registry, package, extraction and PR check evidence, except the families below | `https://github.com/EffortlessMetrics/cargo-allow/blob/main/docs/schemas/` |
| Candidate preparation plan and receipt | `https://raw.githubusercontent.com/EffortlessMetrics/cargo-allow/main/docs/schemas/` |
| Command-case evidence and CLI reference schemas, where present | `https://cargo-allow.dev/schemas/` |
| Worklist page coverage | `https://effortlessmetrics.com/schemas/` |
| Shared package candidate | `https://effortlessmetrics.dev/schemas/` |

The merge-group receipt omits `$id`. Load it by its local filename,
`merge-group-receipt-v1.schema.json`.

Link each schema by filename in this catalog and describe its producer and
scope. Run `python3 -B scripts/test-schema-catalog.py`
from the repository root with Python 3 and `rustdoc` on your path. The test
renders this page in a temporary directory, compares local JSON links with
files in both directions and checks the documented URI bases and identifiers.
It uses the Python standard library and the installed Rust toolchain. It
does not build a crate, run the examples or fetch schema URLs. Run the
producer's conformance tests for payload changes.

## Baseline Debt Counts

Baseline debt can appear in two related but distinct places:

- `baseline_debt` is an outcome-status count. It reflects current check results
  that were classified as baseline debt outcomes.
- `policy_baseline_debt` is a policy-ledger count. It reflects retained
  `classification = "baseline_debt"` entries that remain in `policy/allow.toml`
  even when the current findings match and `check --mode no-new` passes.

Report JSON may include `summary.policy_baseline_debt` when the policy-level
count is higher than the outcome-level `summary.baseline_debt`. Check receipts
use the same distinction under `counts.policy_baseline_debt`. Consumers should
use the policy-level field for debt-burn-down metrics and the outcome-level
field for current check-status accounting.

For debt changes in `diff.policy_changes`, read each row's `kind` and
`severity` together.

| Kind | Transition | Severity |
| --- | --- | --- |
| `baseline_debt_added` | New entry classified as `baseline_debt` | `fail` |
| `baseline_debt_introduced` | Existing entry reclassified as `baseline_debt` | `fail` |
| `baseline_debt_normalized` | Existing `baseline_debt` entry given another nonempty classification | `improvement` |

Review the underlying exception before accepting a classification change.
Other rows can still make the [net posture](../pr-posture.md#net-posture)
worse.

The severity of `link_removed` and `link_added` depends on the references.
For example, removing a local file link fails. See
[evidence and link changes](../policy-weakening.md#evidence-and-link-changes).
For creation dates, `created_removed` fails, `created_changed` requires
review and `created_added` counts as an improvement.

Added local evidence references that are missing or invalid in the scanned
source tree remain `evidence_added` rows, but their severity is `fail` and their
message identifies broken local evidence. cargo-allow validates only the local
source-tree path; it does not execute or prove the referenced evidence.

Diff report `policy_changes` use `kind_changed` and `family_changed` when an
existing entry changes the governed exception identity it receipts. These are
failing policy-posture signals because the retained receipt now covers a
different source-exception class. These rows may include an optional
`exception_identity` object with the changed field and before/after values.

Diff report `policy_changes` use `family_rule_added` and
`family_rule_removed` when repository-defined `[[workspace.file_family]]`
rules are added or removed. These are review-required reclassification signals;
they do not claim that any particular file was added or removed. An
`ambiguous_classification` kind is reserved for classifier results that cannot
select one strongest family deterministically.

Diff report `policy_changes` use `owner_unassigned` when an existing reviewed
entry changes from a concrete owner to `owner = "unowned"`. This is a failing
policy-posture signal because retained exceptions must not silently lose
ownership.

Diff report `policy_changes` use `policy_owner_added`,
`policy_owner_changed`, `policy_owner_removed`, and `policy_owner_unassigned`
for top-level ledger-owner changes. These rows use the synthetic `allow_id`
value `policy.owner`. Removing a concrete policy owner or changing it to
`unowned` is failing policy weakening, adding a concrete owner is an
improvement, and changing one concrete owner to another requires review. These
rows may include an optional `metadata` object with the before/after owner.

Diff report `policy_changes` use `policy_status_weakened`,
`policy_status_tightened`, and `policy_status_changed` for top-level policy
status changes. These rows use the synthetic `allow_id` value `policy.status`.
Changing `active` to `advisory` or removing an active status is failing policy
weakening; changing `advisory` or an unset status to `active` is a policy
improvement; other status transitions require review. These rows may include an
optional `policy_status` object with before/after status values.

Diff report `policy_changes` use `requirement_loosened` and
`requirement_tightened` for policy-level `[requirements]` changes. The
`allow_id` field is a synthetic stable path such as
`requirements.owner_required` because these are ledger policy controls rather
than individual allow entries. Loosening is a failing policy-posture signal;
tightening is a policy improvement. These rows may include an optional
`requirement` object with the changed requirement and before/after boolean
values.

Diff report `policy_changes` use `workspace_ignored_added` and
`workspace_ignored_removed` for source-tree inventory exclusions. Added ignored
scopes fail because they can hide findings from the scan; removed ignored
scopes are improvements. `workspace_generated_added` and
`workspace_generated_removed` report generated-code scope changes. Added
generated scopes require review because they can reclassify non-Rust inventory,
while removed generated scopes are improvements. These rows use synthetic
`allow_id` values such as `workspace.ignored` or `workspace.generated`, and may
include an optional `scope` object with the added or removed source-tree scope.

Diff report `policy_changes` use `scope_changed` for source-tree scope retargets
that are neither broadening nor narrowing, such as exact path changes or sibling
glob replacements. Consumers should treat these as review-required changes
because the retained exception now covers a different source-tree surface.
They also use `selector_changed` for equal-precision structural selector
retargets, such as changing `container`, `callee`, `symbol`, or snippet hash
values without changing the selector precision score. Line hints are excluded
from this identity signal. Rows with `selector_changed` may also include an
optional `selector_identity` object listing the structural selector fields whose
normalized values changed.
Rows with `selector_precision_decreased` or `selector_precision_increased` may
also include an optional `selector_precision` object with before/after scores
and the selector fields added or removed. This lets consumers classify selector
weakening without parsing the human `message` string.
Rows with `scope_broadened`, `scope_narrowed`, or `scope_changed` may also
include an optional `scope` object with the changed scope carrier and normalized
before/after source-tree scopes. This lets consumers review scope movement
without parsing the human `message` string.
The same row kinds may also be summarized in
`diff.summary.scope_broadened`, `diff.summary.scope_changed`,
`diff.summary.scope_narrowed`, `diff.summary.selector_changed`,
`diff.summary.selector_precision_decreased`, and
`diff.summary.selector_precision_increased`.
Rows with `occurrence_limit_loosened` or `occurrence_limit_tightened` may also
include an optional `occurrence_limit` object with before/after count values.
This lets consumers distinguish capped baseline changes from unlimited approval
without parsing the human `message` string.
Rows with `created_added`, `created_changed`, `created_removed`,
`expiry_extended`, `expiry_shortened`, `review_after_extended`, or
`review_after_shortened` may also include an optional `lifecycle` object with
the changed lifecycle field and before/after values.
Rows with `evidence_added`, `evidence_removed`, `link_added`, or `link_removed`
may also include an optional `evidence` object with the changed collection and
added/removed values. `evidence_added` is an improvement for typed evidence
references, but review-required when the added value is weak evidence such as an
unstructured string, unknown prefix, or empty typed reference, and fails when
added local evidence is invalid, missing, or outside the compared inventory.
Weak or broken evidence additions may also be counted in
`diff.summary.weak_evidence_added` or `diff.summary.broken_evidence_added`.
`evidence_removed` fails when typed evidence is removed, improves posture when
only weak evidence is removed and typed evidence remains, and requires review
when weak evidence is removed without any remaining typed evidence.
Those severities may also be summarized in
`diff.summary.evidence_removal_failures`,
`diff.summary.evidence_removal_review_items`, and
`diff.summary.evidence_removal_improvements`.
`link_removed` fails for local traceability-link removal, improves posture when
only weak traceability links are removed and typed traceability remains, and
otherwise requires review. `link_added` follows the same
improvement/review/fail local-link rules as added evidence. Weak or broken link
additions may also be counted in `diff.summary.weak_link_added` or
`diff.summary.broken_link_added`. Link-removal severities may also be
summarized in `diff.summary.link_removal_failures`,
`diff.summary.link_removal_review_items`, and
`diff.summary.link_removal_improvements`.
Rows with `owner_added`, `owner_changed`, `owner_removed`, `owner_unassigned`,
`reason_added`, `reason_changed`, `reason_removed`, `classification_added`,
`classification_changed`, `classification_removed`,
`baseline_debt_introduced`, or `baseline_debt_normalized` may also include an
optional `metadata` object with the changed field and before/after values.

## Evidence Prefix Vocabulary

Evidence strings may use typed prefixes so cargo-allow can distinguish local
source-tree evidence from offline traceability. The policy parser owns this
vocabulary; [common.v1.json](common.v1.json) mirrors it for schema consumers.

| Prefix | Aliases | Treatment |
|---|---|---|
| `doc:` | | Local source-tree file reference |
| `spec:` | | Local source-tree file reference |
| `adr:` | | Local source-tree file reference |
| `ripr:` | | Local source-tree file reference |
| `unsafe-review:` | `unsafe_review:` | Local source-tree file reference |
| `coverage:` | | Local source-tree file reference |
| `test:` | | Traceability only; not executed or resolved |
| `cargo:` | | Traceability only; not executed or resolved |
| `issue:` | | Traceability only; not resolved over the network |
| `pr:` | | Traceability only; not resolved over the network |
| `legacy-policy:` | `legacy_policy:` | Traceability only |

Unknown prefixes and unstructured strings are reported as weak evidence, not as
broken local links. Empty traceability targets are also weak evidence.

## Broken Evidence Links

Report JSON may include `summary.broken_evidence_links` and
`trend.broken_evidence_links` when local evidence or link references such as
`doc:`, `spec:`, `adr:`, `ripr:`, `unsafe-review:`, or `coverage:` point
outside the source tree, point to a directory or symlinked path component, or
point to a missing file.
Receipts may use the same optional count under `counts.broken_evidence_links`.

Report JSON may include `summary.weak_evidence_references` and
`trend.weak_evidence_references` when retained evidence or link strings are
unstructured or use unknown prefixes. Receipts may use the same optional count
under `counts.weak_evidence_references`. These references are not broken local
links and do not, by themselves, fail `check`; they remain visible so teams can
replace weak evidence or traceability references with recognized prefixes.

Report JSON may also include `summary.policy_missing_evidence` and
`trend.policy_missing_evidence` when retained non-baseline policy entries have
no evidence references even though they otherwise match current findings.
Receipts may use the same optional count under
`counts.policy_missing_evidence`. This is distinct from outcome-level
`evidence_missing`, which reflects enforced evidence requirements.

Read-only reporting and adoption producers treat these as evidence-health
signals so inventory and repair queues can still be emitted. That includes
`audit`, `diff`, `explain`, `list`, `worklist`, `propose`, and `prune --stale`
dry-run artifacts. `check` fails closed on broken local evidence links while
still including the count in saved report and receipt artifacts when those
outputs are requested. `doctor` reports invalid policy state, `add` validates
evidence before writing a reviewed entry, and `prune --stale --write`
revalidates the remaining policy before writing. Use
`cargo-allow worklist --broken-evidence --format json` for the
broken-link repair queue,
`cargo-allow worklist --weak-evidence --format json` for
unstructured or unknown-prefix evidence/link cleanup, and
the default `cargo-allow worklist --format json` queue for retained entries
that still need evidence references. Use
`cargo-allow worklist --missing-evidence --format json` to focus only those
missing-evidence entries.
Worklist JSON items for broken or weak evidence/link diagnostics may include an
optional `evidence_reference` object with the original evidence string,
normalized prefix/target metadata, diagnostic status, optional diagnostic
category, and diagnostic message. Read `status` and the optional `category`
to choose a repair without parsing the message. The same values appear in
`explain` under `evidence_references` and `link_references`.

| Local file status | Category | Action |
| --- | --- | --- |
| `local_file_present` | `present` | No path repair needed. Review what the file proves separately. |
| `local_file_missing` | `missing` | Restore the file or correct the reference. |
| `local_file_not_inventoried` | `outside_inventory` | The file exists locally. Track it if it belongs in the repository, or cite a tracked file. |
| `invalid_local_path` | `invalid_local_path` | Use a valid file path relative to the repository root. |

**Migration for v1 readers (#4345).** The source candidate adds
`local_file_not_inventoried` and `outside_inventory`. Extend exhaustive
matches and update pinned schemas before consuming these reports. Older
reports used `local_file_missing` for both absent and uninventoried files.
Both cases still count as broken links and block `check`. The other
categories remain `not_local`, `unknown_prefix`, and `untyped`.

This object is evidence metadata; `work_items[].path` remains the source-tree
path for source-backed work or a local evidence path for broken local evidence
links.

## Compatibility Coverage

The test suite parses the current report, receipt, diff, list, explain,
worklist, prune, propose, add, migrate, and doctor JSON renderers as JSON and
checks the shared v1 source-tree contract fields. That protects the artifact
root shape from accidental manual-rendering drift.
Doctor artifacts may include optional `config.broken_evidence_links` and
`config.weak_evidence_references` counts when setup diagnostics can load a
policy model. When a policy model is available, current doctor artifacts emit
these counts even when they are zero so healthy evidence setup is explicit. The
fields are omitted when no policy model is available.
When no policy config is found, doctor JSON may include
`config.suggested_init_command`. The source candidate offers a
`cargo-allow init --dry-run --root …` preview for the diagnosed tree.
This optional display string is omitted when a config is found or the
path cannot be rendered safely. Older producers can suggest a live write.
Use `config.found` to check for a policy.
Doctor config metadata follows omit-when-absent semantics: `config.found` is
always present, while absent path, policy metadata, validity, and diagnostics
are omitted instead of represented as JSON `null`. Evidence counters retain
their existing behavior: present, including zero, when a policy model loads;
omitted when no policy model is available.
Doctor JSON always includes `file_families.configured` and
`file_families.conflicts`. Configured rows identify each validated custom rule
and report the number of selected inventory files it classified. Conflict rows
preserve the path and all equally specific candidate rule IDs and family codes;
they are classification diagnostics, not policy approval or file exclusion.

Black-box integration tests also parse saved JSON artifacts written by the
`cargo-allow` binary itself, including `--output` report-style artifacts,
`check --receipt` and `diff --receipt` receipts, and `--summary-output` add/propose/migrate
summaries. That protects the CLI file output boundary from drifting away from
the renderer-level schema contract.

Schema compatibility tests also lock:

- schema document metadata, including `$schema`, `$id`, and `title`;
- the exact top-level property set for each schema;
- the exact top-level required-field set for each schema;
- rendered sample artifacts against their registered schema top-level fields;
- `additionalProperties = false` at the artifact root and nested object schema
  nodes;
- shared source-tree inventory source values, including `git_tracked`,
  `git_index_staged_candidate`, `filesystem_fallback`,
  `filesystem_include_untracked`, and `unknown`
  renderer defaults;
- shared evidence prefix, evidence-reference status, and diagnostic category vocabularies, including
  canonical prefixes, parser-recognized aliases, local-file evidence prefixes,
  traceability-only evidence prefixes, and evidence diagnostic statuses;
- artifact-local fragments mirrored in `common.v1.json` keep the same wire
  shape, including structural identity and diff posture detail fragments;
- report and receipt command producer values;
- shared claim-boundary and scanner-limitation vocabularies;
- report and receipt top-level status values;
- match-status vocabularies where artifacts expose current ledger status;
- governed source-exception kind vocabularies where artifacts expose finding or
  allow-entry kinds;
- structural identity fields where artifacts expose finding identity;
- `report.diff` posture, severity, finding-change, and policy-change
  vocabularies for PR posture weakening and improvement signals; and
- the `worklist` artifact's queue item kind, risk, and difficulty
  vocabularies; and
- `worklist` and `explain` proof commands remain standalone `cargo-allow`
  commands; and
- the `add`, `propose`, `refresh`, `prune`, and `migrate` artifacts'
  `mutation_receipt` envelopes (GOAL-0004 PR 5) keep the required field set and
  `cargo-allow.mutation-receipt.v1` `schema_id`.

This is not a promise that every field is permanently frozen. Breaking changes
should either preserve the existing `*.v1` contract or introduce a new schema ID
and update the schema file, tests, and this index together.

## Consumer Guidance

Use JSON artifacts for automation:

- `report` and `receipt` for CI gates and stored no-new evidence.
- `diff` for PR posture review.
- `worklist` for agent routing.
- `list` and `explain` for policy lookup and interactive tooling.
- `doctor` for setup diagnostics before wider scans, including root discovery,
  inventory mode, config discovery, policy validation, and local evidence-file
  diagnostics.
- `propose` for generated-baseline review.
- `add` for one finding-to-policy-entry proposal summary.
- `migrate` for legacy-policy conversion receipts.
- `prune` for stale-entry cleanup previews or write receipts.
- `spec-system` for opt-in proposal/spec/ADR/plan/goal/support-tier/closeout
  graph reports.

Do not parse human, Markdown, SARIF, or HTML output as the primary contract when
a JSON artifact exists for the same workflow. Markdown and HTML are review
surfaces; JSON is the machine surface. SARIF is for code-scanning ingestion.
Its run properties may include advisory policy/evidence-health counts such as
`policy_baseline_debt`, `policy_missing_evidence`, `broken_evidence_links`, and
`weak_evidence_references`. SARIF run properties may also include an optional
`evidence_repair_queues` array with `signal`, `label`, machine `route_kind`,
optional `item_kind`, optional `worklist_filter`, `count`, and exact
`cargo-allow worklist ... --format json` command rows for those advisory
evidence-health signals, but SARIF results remain limited to non-matched
source-tree outcomes rather than synthetic policy-health rows.

## Boundary

A passing check can include new findings in shadow or advisory lanes.
For a [no-new claim](../claim-boundaries.md#current-valid-claims), use a
passing `check --mode no-new` report with complete coverage of the
selected inventory and `summary.new = 0`. In the corresponding check
receipt, look for `counts.new`.

```text
No new unreceipted findings were found in scanned source-tree inventory.
```

The scan cannot establish the following stronger claim.

```text
No unsafe, panic, lint suppression, or policy exception exists outside the
syntax-visible inventory that cargo-allow scanned.
```

cargo-allow does not invoke Cargo metadata, Cargo commands, rustc, Clippy,
build scripts, proc macros, external evidence tools, or repository code for
these scans. External evidence tools include dependency policy, crate audit,
test adequacy, unsafe review, and coverage tools whose outputs may be linked as
evidence but are not executed by cargo-allow.
