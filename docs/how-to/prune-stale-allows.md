# Prune Stale Allows

Use `prune` when policy entries no longer match current source-tree findings.

> Maturity: `prune` is Stable in published `0.1.11` and Stabilizing on current
> main. See the [command maturity table](../status/SUPPORT_TIERS.md#command-maturity).

## Preview First

The following commands preview **all stale entries**.

```bash
cargo-allow prune --stale --dry-run
```

Use a separate file to save the preview as JSON.

```bash
cargo-allow prune \
  --stale \
  --dry-run \
  --format json \
  --output target/cargo-allow/prune-preview.json
```

Review the candidate list before writing. Do not prune entries that are
ambiguous or poorly understood.

### Preview one entry on a source build

Replace `allow-0042` with one ID from the preview. Use the same checkout,
policy and inventory for both commands. If you used `--include-untracked`,
keep it when you narrow the selection.

```bash
cargo-allow prune --allow-id=allow-0042 --dry-run
```

Only the selected stale entry can appear in this preview or its removal
receipt. A known ID that is still in use yields no removal. An unknown ID
returns a usage error.

## Artifact Scope

The `cargo-allow.prune.v1` JSON artifact is a cleanup candidate list, not a
full projection of each policy entry. Each `stale_entries` item includes the
entry identity, kind, optional family, owner, classification, effective scope,
and reason. It intentionally omits source `path`, `glob`, and `selector`
details; use `list` or `explain` when you need that source context before
approving removal.

On current source builds, `removed_toml_blocks` in the JSON preview shows
the rendered TOML that the candidates would remove. Published `0.1.11`
shows these blocks only in the human preview. Run
`cargo-allow prune --stale --dry-run` to inspect them on that release.

## Write

Keep the selection you reviewed. Prune scans again when it writes. If the
source, inventory or policy changed, preview again before proceeding.

- **One entry on a source build.** Repeat the single-entry preview with
  the same `--allow-id` and replace `--dry-run` with `--write`.
- **All stale entries.** Only after reviewing every candidate, repeat
  the `--stale` preview with `--write` in place of `--dry-run`. Omitting
  `--allow-id` selects every entry that the new scan finds stale.

Keep any `--root`, `--config` and `--include-untracked` options. If you saved
a JSON preview, choose a different `--output` path for the write. Check the
policy diff and rerun the gate with the same settings. For a default setup,
run the following command.

```bash
cargo-allow check --mode no-new
```

Current source builds remove the selected `[[allow]]` blocks from the original
ledger bytes. Surviving entries, header text, comments outside those blocks,
BOM, quotes, and line endings are preserved. The removal includes each selected
entry's nested tables and its final statement's trailing comment and newline;
comments and blank lines after that statement remain.

If removing the final entry from a headerless ledger leaves only whitespace
or a BOM, prune appends the minimal `policy = "cargo-allow"` header to those
retained bytes. The result is an explicit, readable empty ledger that can
receive a later entry. Existing comments or headers need no added scaffolding.
Empty and whitespace-only policy input still refuses.

Inline allow arrays and entries interleaved with unrelated tables refuse when
they cannot be removed without changing other policy data. Implicit generated
IDs also refuse when removal would renumber surviving entries; assign explicit
IDs before retrying. A refusal leaves the policy unchanged. The normal byte
limit, validation, remaining-evidence checks, lock, preimage digest, and atomic
replacement still apply. `removed_toml_blocks` remains a canonical preview,
so use the resulting Git diff to inspect the exact source-byte removal.

## Claim Boundary

Prune only edits policy. It does not edit source files, compile code, execute
repository code, or prove removed exceptions were safe.

Reference: [Source exception ledger](../source-exception-ledger.md).
