use allow_core::{CargoAllowError, CargoAllowErrorKind, CargoAllowResult};
use allow_report::{ReleaseChannelV1, ReleaseIdentityV1, ReleaseVersionV1};
use clap::Parser;
use serde::Serialize;

const RELEASE_IDENTITY_SCHEMA: &str = "cargo-allow.release-identity.v1";

/// Validate and project one release identity for repository automation.
#[derive(Debug, Clone, Parser)]
#[command(disable_version_flag = true)]
pub(crate) struct ReleaseIdentityArgs {
    /// Canonical stable or numbered release-candidate version.
    #[arg(long)]
    pub(super) version: String,
    /// Observed Git tag. Omit only for nonpublishing rehearsal; the canonical tag is derived.
    #[arg(long, alias = "observed-tag")]
    pub(super) tag: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct ReleasePrecedenceProjectionV1 {
    major: u64,
    minor: u64,
    patch: u64,
    is_stable: bool,
    rc_ordinal: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct ReleaseIdentityProjectionV1 {
    schema: &'static str,
    result: &'static str,
    version: String,
    tag: String,
    tag_source: &'static str,
    channel: &'static str,
    rc_ordinal: Option<u32>,
    github_prerelease: bool,
    release_record_path: String,
    github_note_path: String,
    precedence: ReleasePrecedenceProjectionV1,
}

pub(super) fn cmd_release_identity(args: &ReleaseIdentityArgs) -> CargoAllowResult<()> {
    let projection = build_release_identity_projection(&args.version, args.tag.as_deref())?;
    let rendered = serde_json::to_string_pretty(&projection).map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Internal,
            format!("failed to render release identity projection: {error}"),
        )
    })?;
    crate::emit_text(None, &rendered)?;
    Ok(())
}

fn build_release_identity_projection(
    version: &str,
    observed_tag: Option<&str>,
) -> CargoAllowResult<ReleaseIdentityProjectionV1> {
    let parsed_version = ReleaseVersionV1::parse(version).map_err(invalid_release_identity)?;
    let github_prerelease = parsed_version.channel().github_prerelease();
    let (tag, tag_source) = match observed_tag {
        Some(tag) => (tag.to_string(), "observed"),
        None => (parsed_version.tag(), "derived"),
    };
    let identity = ReleaseIdentityV1::parse(version, &tag, github_prerelease)
        .map_err(invalid_release_identity)?;
    let (channel, rc_ordinal) = match identity.version().channel() {
        ReleaseChannelV1::Stable => ("stable", None),
        ReleaseChannelV1::ReleaseCandidate { ordinal } => ("release_candidate", Some(ordinal)),
    };
    let (major, minor, patch, stable_flag, precedence_ordinal) = identity.version().precedence();
    // #3788: the exact evidence paths are projected from the validated
    // identity, never re-derived by consumers from raw version/tag text.
    let canonical_version = identity.version().as_str();
    let release_record_path = format!("docs/release/{canonical_version}.md");
    let github_note_path = format!("docs/release/github/v{canonical_version}.md");

    Ok(ReleaseIdentityProjectionV1 {
        schema: RELEASE_IDENTITY_SCHEMA,
        result: "validated",
        version: canonical_version.to_string(),
        tag: identity.tag().to_string(),
        tag_source,
        channel,
        rc_ordinal,
        github_prerelease,
        release_record_path,
        github_note_path,
        precedence: ReleasePrecedenceProjectionV1 {
            major,
            minor,
            patch,
            is_stable: stable_flag == 1,
            rc_ordinal: (stable_flag == 0).then_some(precedence_ordinal),
        },
    })
}

fn invalid_release_identity(error: allow_report::ReleaseIdentityErrorV1) -> CargoAllowError {
    // This validator is stateless: it sees only --version/--tag and no policy
    // input, so the per-kind InvalidConfig hint (init/--config) would send the
    // operator to the wrong repair. Attach the remedy for the exact failure
    // instead (#4652); the kind stays InvalidConfig (E0002 unchanged).
    let next_step: String = match &error {
        allow_report::ReleaseIdentityErrorV1::MalformedVersion { .. } => {
            "pass a canonical supported version: stable MAJOR.MINOR.PATCH or numbered MAJOR.MINOR.PATCH-rc.N (for example 0.2.0 or 0.2.0-rc.1), then retry.".to_string()
        }
        allow_report::ReleaseIdentityErrorV1::TagMismatch { expected, .. } => format!(
            "the canonical tag for this version is `{expected}`; pass that tag with --tag (or --observed-tag) or correct --version, then retry."
        ),
        // The remaining variants are unreachable from this command (they
        // cover candidate-package and independent-package checks elsewhere);
        // keep one conservative action should that ever change.
        _ => "pass a --version/--tag pair that forms one supported release identity, then retry."
            .to_string(),
    };
    CargoAllowError::with_kind(
        CargoAllowErrorKind::InvalidConfig,
        format!("release identity validation failed: {error}"),
    )
    .with_next_step(next_step)
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn stable_rehearsal_derives_the_canonical_tag() -> Result<(), String> {
        let projection =
            build_release_identity_projection("0.2.0", None).map_err(|error| error.to_string())?;
        if projection
            != (ReleaseIdentityProjectionV1 {
                schema: RELEASE_IDENTITY_SCHEMA,
                result: "validated",
                version: "0.2.0".to_string(),
                tag: "v0.2.0".to_string(),
                tag_source: "derived",
                channel: "stable",
                rc_ordinal: None,
                github_prerelease: false,
                release_record_path: "docs/release/0.2.0.md".to_string(),
                github_note_path: "docs/release/github/v0.2.0.md".to_string(),
                precedence: ReleasePrecedenceProjectionV1 {
                    major: 0,
                    minor: 2,
                    patch: 0,
                    is_stable: true,
                    rc_ordinal: None,
                },
            })
        {
            return Err(format!("unexpected stable projection: {projection:?}"));
        }
        Ok(())
    }

    #[test]
    fn observed_rc_tag_projects_prerelease_posture() -> Result<(), String> {
        let projection = build_release_identity_projection("0.2.0-rc.1", Some("v0.2.0-rc.1"))
            .map_err(|error| error.to_string())?;
        if projection.tag_source != "observed"
            || projection.channel != "release_candidate"
            || projection.rc_ordinal != Some(1)
            || !projection.github_prerelease
            || projection.release_record_path != "docs/release/0.2.0-rc.1.md"
            || projection.github_note_path != "docs/release/github/v0.2.0-rc.1.md"
            || projection.precedence
                != (ReleasePrecedenceProjectionV1 {
                    major: 0,
                    minor: 2,
                    patch: 0,
                    is_stable: false,
                    rc_ordinal: Some(1),
                })
        {
            return Err(format!("unexpected RC projection: {projection:?}"));
        }
        Ok(())
    }

    #[test]
    fn observed_tag_mismatch_fails_closed() -> Result<(), String> {
        let error = build_release_identity_projection("0.2.0-rc.1", Some("v0.2.0"))
            .err()
            .ok_or_else(|| "mismatched observed tag was accepted".to_string())?;
        if error.kind() != CargoAllowErrorKind::InvalidConfig
            || !error.to_string().contains("does not match expected tag")
        {
            return Err(format!("unexpected mismatch error: {error}"));
        }
        let next_step = error
            .next_step()
            .ok_or_else(|| "mismatch error is missing a typed next step".to_string())?;
        if !next_step.contains("`v0.2.0-rc.1`")
            || !next_step.contains("the canonical tag for this version is")
            || next_step.contains("cargo-allow init")
        {
            return Err(format!("unexpected mismatch next step: {next_step}"));
        }
        Ok(())
    }

    #[test]
    fn unsupported_prerelease_fails_closed() -> Result<(), String> {
        let error = build_release_identity_projection("0.2.0-beta.1", None)
            .err()
            .ok_or_else(|| "unsupported prerelease was accepted".to_string())?;
        if error.kind() != CargoAllowErrorKind::InvalidConfig
            || !error
                .to_string()
                .contains("only supported prerelease form is rc.N")
        {
            return Err(format!("unexpected prerelease error: {error}"));
        }
        let next_step = error
            .next_step()
            .ok_or_else(|| "prerelease error is missing a typed next step".to_string())?;
        if !next_step.contains("MAJOR.MINOR.PATCH-rc.N")
            || !next_step.contains("pass a canonical supported version")
            || next_step.contains("cargo-allow init")
        {
            return Err(format!("unexpected prerelease next step: {next_step}"));
        }
        Ok(())
    }

    #[test]
    fn command_is_installed_but_hidden_from_product_help() -> Result<(), String> {
        let mut command = crate::cli::CargoAllowCli::command();
        command.build();
        let release_identity = command
            .get_subcommands()
            .find(|subcommand| subcommand.get_name() == "release-identity")
            .ok_or_else(|| "release-identity command is not installed".to_string())?;
        if !release_identity.is_hide_set() {
            return Err("release-identity must remain hidden".to_string());
        }
        let help = command.render_help().to_string();
        if help.contains("release-identity") {
            return Err("hidden release-identity leaked into root help".to_string());
        }
        Ok(())
    }
}

#[test]
fn fallback_variant_carries_the_conservative_next_step() -> Result<(), String> {
    // The GithubPrereleaseMismatch variant is unreachable from this CLI (the
    // github_prerelease flag is computed from the parsed version itself), but
    // the fallback next step must stay typed and free of the generic
    // policy-config hint so the wrong remediation can never fire (#4652).
    let error = invalid_release_identity(
        allow_report::ReleaseIdentityErrorV1::GithubPrereleaseMismatch {
            expected: true,
            actual: false,
        },
    );
    if error.kind() != CargoAllowErrorKind::InvalidConfig {
        return Err(format!("unexpected kind: {:?}", error.kind()));
    }
    let next_step = error
        .next_step()
        .ok_or_else(|| "fallback error is missing a typed next step".to_string())?;
    if !next_step.contains("--version/--tag pair") {
        return Err(format!("unexpected fallback next step: {next_step}"));
    }
    if next_step.contains("cargo-allow init") || next_step.contains("--config") {
        return Err(format!(
            "fallback next step must not carry the policy-config hint: {next_step}"
        ));
    }
    Ok(())
}
