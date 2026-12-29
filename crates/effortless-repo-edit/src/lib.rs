//! Coordinate single-file edits in a repository with target locks, digest
//! checks and backups.
//!
//! cargo-allow uses this crate to write reviewed policy changes. The writer
//! works directly on files without invoking Cargo, compiling the project or
//! executing repository code. Scanning and policy decisions stay with the caller.
//!
//! Resolve the target under the repository root, acquire its
//! [`MutationLock`] and keep the guard until the operation finishes.
//! Other writers need to follow the same protocol.
//! Passing a lock identity in a request records it without acquiring a lock.
//!
//! ## Update a file only if it still matches the reviewed bytes
//!
//! Here `root` is a [`PathBuf`](std::path::PathBuf) containing an existing
//! `policy.toml`. The first attempt uses a stale digest and leaves the file
//! alone. The second uses the digest of the reviewed bytes. To keep a
//! recovery copy as well, see [`apply_single_target_preserving_backups`].
//!
//! ```
//! use effortless_repo_edit::{
//!     MutationLock, SingleTargetApplyMode, SingleTargetApplyRequest,
//!     apply_single_target_with_target_and_expected_digest, resolve_mutation_target,
//!     sha256_v1_bytes,
//! };
//! use std::fs;
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! # let root = std::env::temp_dir().join(format!("repo-edit-example-{}", std::process::id()));
//! # fs::create_dir(&root)?;
//! let path = root.join("policy.toml");
//! # fs::write(&path, "enabled = false\n")?;
//! let target = resolve_mutation_target(&path, &root)?;
//! let lock = MutationLock::acquire_for_target(&target)?;
//! let reviewed = sha256_v1_bytes(&fs::read(&path)?);
//! let request = SingleTargetApplyRequest {
//!     repository_root: &root,
//!     target: &path,
//!     mode: SingleTargetApplyMode::AtomicReplace,
//!     contents: "enabled = true\n",
//!     caller_reference: None,
//!     lock_identity: Some(target.target_fingerprint().to_owned()),
//! };
//! let apply = apply_single_target_with_target_and_expected_digest;
//! let stale = apply(request.clone(), &target, &sha256_v1_bytes(b"older"));
//! assert!(!stale.receipt.applied());
//! assert_eq!(sha256_v1_bytes(&fs::read(&path)?), reviewed);
//! let updated = apply(request, &target, &reviewed).into_result()?;
//! assert_eq!(updated.receipt.bytes_before_digest, Some(reviewed));
//! drop(lock);
//! # fs::remove_file(path)?;
//! # fs::remove_dir(root)?;
//! # Ok(())
//! # }
//! ```
//!
//! ## Recovery
//!
//! Read [`SingleTargetApplyResponse::receipt`] before converting a response
//! to a result if you need the recorded failure details. A successful rename
//! can be followed by a failed directory sync. Inspect the target and any
//! backup before retrying. The two files are updated separately.
//!
//! ## Product-neutrality contract (#2969)
//!
//! The runtime uses sha2 and, on Windows, winapi-util for file identity. The
//! `allow_core` references in error.rs doc-comments are deliberate
//! byte-compatibility contracts (stable_hash_hex, json_escape) preserving
//! lock-key and receipt identity across the shared/product split —
//! documentation, not dependencies, enforced by byte-compat tests. No
//! product crate may appear in the dependency graph. Registry publication
//! posture is decided by #3386.

mod apply_receipt;
mod atomic_write;
mod containment;
mod digest;
mod error;
mod mutation_lock;
mod mutation_target;
mod parity;
mod single_target_apply;
mod target_identity;

pub use apply_receipt::{
    APPLY_RECEIPT_CLAIM_BOUNDARY, APPLY_RECEIPT_SCHEMA_ID, APPLY_RECEIPT_SCHEMA_VERSION,
    ApplyOperation, ApplyReceiptV1, AtomicityClass, TargetOutcome, render_apply_receipt_json,
};
pub use atomic_write::{
    write_file, write_file_create_new_atomic, write_file_create_new_atomic_with_permissions,
    write_file_no_overwrite, write_file_with_fresh_backup,
};
pub use containment::assert_path_within_root;
pub use containment::strip_verbatim_prefix;
pub use digest::sha256_v1_bytes;
pub use error::{RepoEditError, RepoEditResult, json_escape, stable_hash_hex};
pub use mutation_lock::MutationLock;
pub use mutation_target::{
    MutationTarget, MutationTargetOwnership, assert_target_identity_for_replace,
    assert_target_leaf_identity_for_replace, assert_target_matches_held, lock_path_for_target,
    resolve_mutation_target,
};
#[doc(hidden)]
pub use parity::parity_contract_paths;
pub use single_target_apply::{
    SingleTargetApplyMode, SingleTargetApplyRequest, SingleTargetApplyResponse,
    apply_single_target, apply_single_target_preserving_backups, apply_single_target_with_target,
    apply_single_target_with_target_and_expected_digest,
};
pub use target_identity::canonicalize_lexically;

#[cfg(test)]
mod mutation_target_tests;
#[cfg(test)]
mod tests;
