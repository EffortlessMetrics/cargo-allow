//! Maintenance commitments in the cargo-allow support matrix (#3777, #3795).
//!
//! Only the maintainer can change these commitments. A CI run supplies
//! evidence about an implementation and cannot ratify a new policy.

use super::final_support_selection_v1::{FinalSelectionDispositionV1, FinalSupportSelectionV1};
use serde::{Deserialize, Serialize};
use std::fmt;

/// Identity of the decision approved in #3777, comment 8037252531. Pin the
/// typed fields in sorted key order, independent of TOML layout and comments.
/// Change this only when a new ruling supersedes the linked decision.
pub const SUPPORT_POLICY_DECISION_DIGEST: &str =
    "sha256:v1:b5f7f26e1afe7532c77739a262f3badee379c225b662e88519b0c650832e3fc8";

/// The `[support_policy]` section of `docs/support-matrix.toml`.
/// Only a successful [`Self::verify_matrix`] establishes a complete decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CargoAllowSupportPolicyDecisionV1 {
    pub schema_id: String,
    pub schema_version: u32,
    pub product: String,
    pub authority: String,
    pub effective_version: String,
    pub transition: String,
    pub supported_release_window: String,
    pub rollback: String,
    pub rollback_maintenance: String,
    pub prerelease: String,
    pub prerelease_maintenance: String,
    pub older_releases: String,
    pub security_only_lines: Vec<String>,
    pub security_response_target: String,
    pub security_response: Vec<String>,
    pub private_reporting: Vec<String>,
    pub backport_policy: String,
    pub platform_commitment: String,
    pub supported_targets: Vec<String>,
    pub ci_only_targets: Vec<String>,
    pub excluded_channels: Vec<String>,
    pub msrv: String,
    pub msrv_bump_policy: String,
    pub review_triggers: Vec<String>,
    pub claim_boundary: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SupportPolicyErrorV1 {
    NeedsDecision(&'static str),
    Stale,
    Mismatch(String),
}

impl fmt::Display for SupportPolicyErrorV1 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NeedsDecision(key) => write!(f, "missing support decision for {key} (#3777)"),
            Self::Stale => f.write_str("support decision is stale for the selected release"),
            Self::Mismatch(reason) => write!(f, "support decision mismatch: {reason}"),
        }
    }
}

impl std::error::Error for SupportPolicyErrorV1 {}

impl CargoAllowSupportPolicyDecisionV1 {
    /// Bind the approved decision and the proof selection separately. Keeping
    /// them separate lets the release verify both without changing historical
    /// selection records or inferring a promise from a platform tier.
    pub fn verify_matrix(
        matrix: &toml::Value,
        selection: &FinalSupportSelectionV1,
    ) -> Result<Self, SupportPolicyErrorV1> {
        use SupportPolicyErrorV1::{Mismatch, NeedsDecision, Stale};

        if matrix.get("undecided").is_some() {
            return Err(NeedsDecision("undecided"));
        }
        let section = matrix
            .get("support_policy")
            .ok_or(NeedsDecision("support_policy"))?;
        for key in [
            "authority",
            "supported_release_window",
            "security_response_target",
            "backport_policy",
            "platform_commitment",
            "msrv_bump_policy",
        ] {
            let value = section
                .get(key)
                .and_then(toml::Value::as_str)
                .unwrap_or_default()
                .trim();
            if value.is_empty() || value.starts_with("TODO") {
                return Err(NeedsDecision(key));
            }
        }
        let policy: Self = section
            .clone()
            .try_into()
            .map_err(|e: toml::de::Error| Mismatch(e.to_string()))?;
        // The policy has a flat key space. Sorting the keys explicitly
        // keeps the same digest even with serde_json's preserve_order.
        let fields: std::collections::BTreeMap<_, _> = section
            .as_table()
            .ok_or(NeedsDecision("support_policy"))?
            .iter()
            .collect();
        let canonical = serde_json::to_vec(&fields).map_err(|e| Mismatch(e.to_string()))?;
        let digest = allow_core::sha256_v1_bytes(&canonical);
        if digest != SUPPORT_POLICY_DECISION_DIGEST {
            return Err(Mismatch(format!(
                "decision {digest} differs from the #3777 ruling"
            )));
        }
        if matrix
            .get("support_policy_digest")
            .and_then(toml::Value::as_str)
            != Some(SUPPORT_POLICY_DECISION_DIGEST)
        {
            return Err(Stale);
        }
        if selection.release_version != policy.effective_version
            || selection.channel != "stable"
            || selection.github_prerelease
        {
            return Err(Stale);
        }
        selection.verify().map_err(|e| Mismatch(e.to_string()))?;
        if matrix
            .get("rust")
            .and_then(|rust| rust.get("msrv"))
            .and_then(toml::Value::as_str)
            != Some(policy.msrv.as_str())
        {
            return Err(Mismatch(
                "matrix Rust version differs from the decision".into(),
            ));
        }
        let subjects = |dimension: &str, disposition: FinalSelectionDispositionV1| {
            selection
                .rows
                .iter()
                .filter(|row| row.dimension == dimension && row.disposition == disposition)
                .map(|row| row.subject.as_str())
                .collect::<std::collections::BTreeSet<_>>()
        };
        let selected = |dimension| subjects(dimension, FinalSelectionDispositionV1::Selected);
        let excluded = |dimension| subjects(dimension, FinalSelectionDispositionV1::NotIncluded);
        if selected("rust") != [policy.msrv.as_str()].into()
            || selected("platform")
                != policy
                    .supported_targets
                    .iter()
                    .map(String::as_str)
                    .collect()
            || selected("channel")
                != ["crates.io-exact-version-install", "ordinary-latest-install"].into()
            || excluded("platform") != policy.ci_only_targets.iter().map(String::as_str).collect()
            || excluded("channel")
                != policy
                    .excluded_channels
                    .iter()
                    .map(String::as_str)
                    .collect()
            || excluded("sibling-product") != ["cargo-intent-and-cargo-proof"].into()
            || !selected("sibling-product").is_empty()
        {
            return Err(Mismatch("final selection disagrees with the approved targets, channels, product or Rust version".into()));
        }
        Ok(policy)
    }
}
