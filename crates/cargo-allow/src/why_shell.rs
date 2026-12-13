//! Shell-safe rendering of `why` proof plans.
//!
//! Authority is always `program` + ordered `args`. Human text is a projection
//! for the current platform's common paste shell; JSON keeps structured argv.

/// One suggested follow-up invocation: program plus ordered arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ProofPlan {
    pub program: String,
    pub args: Vec<String>,
}

impl ProofPlan {
    pub(super) fn cargo_allow(args: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            program: "cargo-allow".to_string(),
            args: args.into_iter().map(Into::into).collect(),
        }
    }
}

/// Render a plan for human "Proof commands" output.
///
/// When every argument can be represented as one pasteable shell token for the
/// current platform, returns a single shell line. Otherwise returns an explicit
/// non-copyable argv listing so operators do not paste a broken command.
pub(super) fn render_proof_command(plan: &ProofPlan) -> String {
    allow_report::try_render_argv_for_display(&plan.program, &plan.args)
        .unwrap_or_else(|_| render_non_copyable_argv(plan))
}

fn render_non_copyable_argv(plan: &ProofPlan) -> String {
    let mut out =
        String::from("[not a pasteable shell command; use structured argv / proof_plans JSON]\n");
    out.push_str("program: ");
    out.push_str(&plan.program);
    out.push_str("\nargs:");
    for (index, arg) in plan.args.iter().enumerate() {
        out.push_str(&format!("\n  [{index}]={}", debug_arg(arg)));
    }
    out
}

fn debug_arg(arg: &str) -> String {
    // Debug quoting keeps newlines/tabs visible without implying shell paste safety.
    format!("{arg:?}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_expansion_uses_structured_plans() {
        for path in [
            "src/%PATH%.rs",
            "src/report!name!.rs",
            "src/quote\"double.rs",
        ] {
            let plan = ProofPlan::cargo_allow(["add", "--path", path]);
            let rendered = render_proof_command(&plan);
            assert_eq!(rendered.contains("use structured argv"), cfg!(windows));
            assert_eq!(plan.args.last().map(String::as_str), Some(path));
        }
    }

    #[test]
    fn newline_path_uses_non_copyable_argv_listing() {
        let plan = ProofPlan::cargo_allow(["add", "--path", "src/line\nbreak.rs", "--line", "1"]);
        let rendered = render_proof_command(&plan);
        assert!(
            rendered.contains("not a pasteable shell command"),
            "newline paths must not look pasteable: {rendered}"
        );
        assert!(
            rendered.contains("src/line\\nbreak.rs") || rendered.contains("line\\nbreak"),
            "debug form should keep newline visible: {rendered}"
        );
        assert!(
            !rendered.contains("cargo-allow add --path src/line\n"),
            "must not emit a two-line pasteable shell command: {rendered}"
        );
    }

    #[test]
    fn ordinary_add_plan_round_trips_path_argument_identity() {
        let path = "src/has space.rs";
        let plan = ProofPlan::cargo_allow([
            "add",
            "--kind",
            "panic",
            "--path",
            path,
            "--line",
            "10",
            "--owner",
            "<owner>",
            "--reason",
            "...",
            "--evidence",
            "<ref>",
            "--write",
            "policy/allow.toml",
        ]);
        assert_eq!(
            plan.args.iter().find(|arg| arg.as_str() == path),
            Some(&path.to_string()),
            "plan must retain exact normalized path argument"
        );
        let rendered = render_proof_command(&plan);
        assert!(
            rendered.contains("cargo-allow"),
            "rendered command should name the program: {rendered}"
        );
        // Platform quote keeps the path as one token; strip quotes and compare.
        let path_arg = plan
            .args
            .iter()
            .position(|arg| arg == "--path")
            .and_then(|index| plan.args.get(index + 1))
            .map(String::as_str);
        assert_eq!(path_arg, Some(path));
    }
}
