# effortless-repo-edit

Coordinate writes to a single file inside a repository. Most users should
use the [cargo-allow CLI](https://github.com/EffortlessMetrics/cargo-allow)
to review and manage policy entries. Use this library when your tool needs
to coordinate edits with other writers.

## Changes in 0.1.1

Use `apply_single_target_with_target_and_expected_digest` to refuse a write
when the current bytes differ from the bytes you reviewed. Compute the
digest with `sha256_v1_bytes`. Inspect the returned receipt even on failure.
To keep an existing recovery copy, use
`apply_single_target_preserving_backups` in `ReplaceWithBackup` mode or
`write_file_with_fresh_backup`. Both refuse to overwrite the backup.
These three entry points require 0.1.1. The older replacement APIs keep
their existing backup rotation behavior.

## Choose a write mode

Use `SingleTargetApplyRequest` for a repository edit. The caller decides
which paths and changes are allowed. Keep the lock while you read, check
and write. A `lock_identity` in the request only records an identity.

| Mode | Effect |
| --- | --- |
| `CreateNewOnly` | Create a new file. Refuse an existing path. |
| `AtomicReplace` | Replace or create the target without a backup. |
| `ReplaceWithBackup` | Save an existing target before replacing it. Select the backup behavior above. |

The example in `src/lib.rs` shows a stale review failing and a
verified replacement succeeding. Use `cargo test --doc` in the crate to run it.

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

The backup name replaces the original extension with `toml.bak`, so
`policy.txt` and `policy.toml` would share a recovery path.
