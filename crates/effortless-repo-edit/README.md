# effortless-repo-edit

Shared repository-safe mutation substrate (#2602).

Most users should use [cargo-allow](https://github.com/EffortlessMetrics/cargo-allow); `repo-edit` is an internal shared implementation crate for three-product extraction.

## Claim boundary

The workspace implementation resolves targets, coordinates writers and reports
single-target edits. Product layers decide which edits and backup rotations are
allowed. Check the selected archive before relying on these behaviors in an
installed product.

## Concurrent edits and recovery

Use the same temporary directory and lock protocol for all writers. Acquire the
resolved target lock before reading the bytes to edit. Keep it until the write
finishes. If two destinations can share a backup, lock its directory and
the sibling before checking availability. This covers case variants of a
missing name. Use `apply_single_target_preserving_backups` for in-tree edits
that require an unused recovery path. Use `write_file_with_fresh_backup` for
an existing file whose identity the caller checks directly. Both reject a
backup that arrives after the availability check.

A permanent `cargo-allow-locks/lifecycle.lock` in the
temporary directory serializes opening and removing per-target locks. It stays
in place even when idle. The operating system releases the lock on exit.

Forced replacement stages a new file, saves a separate copy of the original
bytes at the `.toml.bak` sibling, rechecks the original and replaces the primary
by rename. The primary stays visible. The two installations can succeed
independently.
After an error, inspect both files before retrying. A failed directory sync
can leave the replacement visible with uncertain durability. Creating a new
file or a fresh backup through the atomic create-only path requires hard-link support.

The backup preserves bytes and Unix permission bits. It does not archive
ownership, ACLs or extended attributes. Windows checks compare the volume and
file index of open handles. Stop older writers before changing
versions. Other programs can still edit files between a check and a rename.

## Packet 2602-A

- `repo-edit::mutation_lock` — alias-convergent lock paths (#2487)
- `repo-edit::containment` — lexical root containment (#1791 / #1825)
- `repo-edit::target_identity` — lexical canonicalization for lock keys

## Packet 2602-D

- `cargo-allow init` applies starter policy via `repo-edit::single_target_apply`

## Packet 2602-C

- `repo-edit::apply_receipt` — portable single-target apply receipt envelope
- `repo-edit::single_target_apply` — containment-checked apply with digests

## Packet 2602-B

- `repo-edit::atomic_write` — temp-write-rename install and create-new overwrite guard

`cargo-allow::io` forwards write helpers through ModuleFacade shims; emit helpers
remain in cargo-allow.
