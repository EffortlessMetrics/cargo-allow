# repo-protocol

Human projection of the shared protocol crate (#2582).

## Claim boundary

The protocol crate defines the provider-neutral
[`RepositorySnapshotV1`](../../crates/effortless-repo-protocol/src/repository_snapshot.rs)
envelope. Its [parity fixture](../../crates/effortless-repo-protocol/src/tests.rs)
checks the sample head commit and dirty state. For the code that reads Git
and builds `RepositorySnapshotIdentity`, see
[`repository_snapshot`](../../crates/effortless-repo-snapshot/src/revision_identity.rs)
in the snapshot crate (#2583).

No Git access, filesystem IO, or product-domain semantics live in this crate.
