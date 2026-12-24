# How the persistent scan cache checks its destination

The CLI uses a local cache to reuse parsed Rust syntax. A cache miss or a
refused write costs another parse. A cache hit still requires the current
source digest and scanner generation. The CLI evaluates policy again on
every scan. Use `check --persistent-cache off` to avoid disk cache access.

## Which directory is eligible

Before opening a store, the CLI checks the selected root and Git ownership
of `target/cargo-allow/cache`. A tracked path, even one deleted from the
working tree, can contain user data. If ownership is unclear the CLI warns
and scans in memory. The [cache guide](../performance-budgets.md) describes
how to handle an unrecognized file. Library callers must reserve their own
directory for trusted cache data.

The root-bound store keeps open handles to the requested root and deepest
existing cache parent. An alias above the root, such as macOS `/var` for
`/private/var`, is acceptable if both spellings identify the same directory.
A symlink or reparse point at the root or on a cache component disables
persistence. This includes some cloud-backed working directories.

## Prevention and detection boundary

On Unix, directory creation starts with the admitted root handle. For each
component, `rustix::fs::openat` requires a directory and refuses to follow
a symlink. If the component is missing, `mkdirat` requests mode `0700`.
The walk opens it with the same checks even if another writer just created
it. Each successful open supplies an owned descriptor for the next step.
These safe APIs replace the local C declarations and raw descriptor
conversion introduced in #3915.

File opens on Unix use native no-follow and nonblocking flags. A named
pipe that takes the place of a regular file cannot make the open wait
for a writer. Header inspection, identity checks and bounded store reads
check the opened file type. Temporary file cleanup checks age and contents
on the same handle before comparing its identity with the path.

On Windows, the walk creates one directory at a time, checks its attributes
for reparse points and rechecks the bound handles before writing. Cache
file opens request the reparse point itself. The Windows walk uses paths
between checks, so a concurrent replacement can change what the next
operation sees.

On both platforms, the writer checks the root, parent, lock, temporary file
and destination around a flush. The final rename and cleanup use path
names. An identity comparison and a later operation are separate steps.
Treat the cache as trusted local storage. Keep it out of shared writable
directories. Checksums detect accidental damage and do not authenticate
the writer.

## Regression checks

Run `cargo test --locked -p allow-rust --lib` for the library and
`cargo test --locked -p cargo-allow --test persistent_cache_cli` for the CLI.

| Test | What it checks |
| --- | --- |
| `unix_creation_starts_from_the_bound_directory` | Replacing the root spelling cannot redirect directory creation to the replacement. |
| `cache_opens_do_not_wait_for_a_fifo_writer` | A child finishes the file checks with no writer connected, and the named pipe survives. |
| `unix_mid_walk_component_swap_is_detected_and_refused` | A substituted symlink stops the flush without changing either store location. |
| `windows_mid_walk_component_swap_is_structurally_refused` | Windows refuses the fixture's directory rename while the handles are held. |
| `injected_temp_artifact_is_a_destination_change_not_an_instrument_failure` | The wrapper reports a changed destination when a temporary file appears. |
| `tracked_scan_cache_is_neither_replaced_nor_restored` | The CLI respects tracked cache paths, including local deletions. |
| `root_bound_store_replaces_an_existing_destination_on_second_dirty_flush` | A legitimate writer can update an existing store. |
