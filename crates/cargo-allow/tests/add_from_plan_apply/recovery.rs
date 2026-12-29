//! Execute the diagnostic's advertised command, including its shell syntax.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

use super::printed_command::run_printed_command;
use super::support::{remove_temp_root, temp_root};
use super::{cargo_allow_command, isolated};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const DEFAULT_POLICY: &str = "policy/allow.toml";
const SELECTED_POLICY: &str = "policies/selected ' policy.toml";
const RECORDED_PLAN: &str = "saved plans/original plan.json";
const SOURCE_TEXT: &str = "pub fn load() -> usize { Some(1).unwrap() }\n";
const SOURCE_PATH: &str = if cfg!(windows) {
    "src/source & (literal).rs"
} else {
    "src/source ' $(touch SHELL-INJECTION) ;.rs"
};

#[derive(Clone, Copy)]
pub(super) enum Refusal {
    Malformed,
    Stale,
    UnknownKind,
}

impl Refusal {
    pub(super) fn check_summary(self, path: &Path, code: &str) -> TestResult {
        let summary: Value = serde_json::from_slice(&fs::read(path)?)?;
        let (class, currentness) = match self {
            Self::Malformed => ("malformed_input", "not_probed"),
            Self::Stale => ("stale_input", "stale"),
            Self::UnknownKind => ("instrument_failure", "partial_or_unavailable"),
        };
        for (field, expected) in [
            ("/operation", "add"),
            ("/result_class", class),
            ("/currentness", currentness),
            ("/reason/code", code),
            ("/posture", "blocking"),
            ("/completeness", "unknown"),
        ] {
            if summary.pointer(field).and_then(Value::as_str) != Some(expected) {
                return Err(format!("expected {field}={expected} in {summary}").into());
            }
        }
        let action = summary.get("primary_action");
        if matches!(self, Self::Stale) {
            let action = action.ok_or("missing stale input decision")?;
            require(
                action.get("kind").and_then(Value::as_str) == Some("decision")
                    && action.get("id").and_then(Value::as_str) == Some("review_stale_input")
                    && action.get("write_posture").and_then(Value::as_str) == Some("read_only")
                    && action.get("program").is_none()
                    && action.get("args").is_none(),
                &format!("stale input cannot authorize a retry: {action}"),
            )?;
        } else {
            require(action.is_none(), "unexpected action for unusable input")?;
        }
        Ok(())
    }
}

fn require(condition: bool, message: &str) -> TestResult {
    if condition {
        Ok(())
    } else {
        Err(message.into())
    }
}

fn require_success(name: &str, output: &Output) -> TestResult {
    require(
        output.status.success(),
        &format!(
            "{name}: status={}, stdout={:?}, stderr={:?}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        ),
    )
}

fn git<S: AsRef<OsStr>>(root: &Path, args: &[S]) -> TestResult<Output> {
    let output = isolated(Command::new("git"))
        .arg("-C")
        .arg(root)
        .args(args)
        .output()?;
    require_success("git recovery fixture", &output)?;
    Ok(output)
}

pub(super) fn printed_regeneration_command<'a>(
    stderr: &'a str,
    recorded_plan: &Path,
) -> TestResult<&'a str> {
    let (_, tail) = stderr
        .split_once("; regenerate with ")
        .ok_or("stale binding rejection lacked regeneration advice")?;
    let printed = tail.lines().next().ok_or("empty regeneration command")?;
    // Also read the old one-line diagnostic so an old-source RED control tests
    // its actual argv, rather than failing only on the new line boundary.
    let old_suffix = format!(
        " ({} already exists and add-finding plans are never overwritten)",
        recorded_plan.display()
    );
    let printed = printed.strip_suffix(&old_suffix).unwrap_or(printed);
    require(
        printed.starts_with("cargo-allow why --plan "),
        "unexpected advertised regeneration command",
    )?;
    Ok(printed)
}

fn init_repository(root: &Path, source_path: &Path, include_untracked: bool) -> TestResult {
    git(root, &["init"])?;
    git(root, &["config", "user.email", "fixture@example.com"])?;
    git(root, &["config", "user.name", "fixture"])?;
    git(root, &["config", "core.autocrlf", "false"])?;
    // Keep the raw filename oracle independent of macOS Git's Unicode rewriting.
    git(root, &["config", "core.precomposeUnicode", "false"])?;
    git(root, &["config", "core.hooksPath", ".git/no-hooks"])?;
    for policy in [DEFAULT_POLICY, SELECTED_POLICY] {
        let init = cargo_allow_command()
            .args(["init", "--root"])
            .arg(root)
            .args(["--config", policy])
            .output()?;
        require_success("init distinct recovery policies", &init)?;
    }
    fs::write(root.join(source_path), SOURCE_TEXT)?;
    git(root, &["add", "--", DEFAULT_POLICY, SELECTED_POLICY])?;
    if !include_untracked {
        git(
            root,
            &[OsStr::new("add"), OsStr::new("--"), source_path.as_os_str()],
        )?;
    }
    git(root, &["commit", "-q", "-m", "recovery fixture"])?;
    // This distinguishes an accidentally added include-untracked flag even
    // when the selected source itself is tracked.
    fs::write(
        root.join("untracked note.txt"),
        "untracked inventory canary",
    )?;
    Ok(())
}

struct RecoveryFixture {
    container: PathBuf,
    root: PathBuf,
    caller: PathBuf,
    paste_cwd: PathBuf,
    source_path: PathBuf,
    include_untracked: bool,
    policy_before: Vec<u8>,
    head_before: Vec<u8>,
    protected: Vec<(PathBuf, Vec<u8>)>,
}

impl RecoveryFixture {
    fn new(include_untracked: bool, source_path: &Path) -> TestResult<Self> {
        Self::prepare(include_untracked, source_path, None)
    }

    fn prepare(
        include_untracked: bool,
        source_path: &Path,
        audit_source: Option<&str>,
    ) -> TestResult<Self> {
        let container = temp_root("add-plan-shell-recovery");
        let root = container.join("selected repo ' & (literal)");
        let caller = container.join("original caller outside repo");
        let paste_cwd = container.join("paste caller outside repo");
        for directory in [
            root.join("src"),
            caller.join("saved plans"),
            paste_cwd.clone(),
        ] {
            fs::create_dir_all(directory)?;
        }
        for cwd in [&caller, &paste_cwd] {
            let probe = isolated(Command::new("git"))
                .current_dir(cwd)
                .args(["rev-parse", "--show-toplevel"])
                .output()?;
            require(
                !probe.status.success(),
                "recovery caller must be outside any Git tree",
            )?;
        }
        init_repository(&root, source_path, include_untracked)?;
        let tracked = git(&root, &["ls-files", "-z"])?;
        let source_is_tracked = tracked
            .stdout
            .split(|byte| *byte == 0)
            .any(|path| path == source_path.as_os_str().as_encoded_bytes());
        require(
            source_is_tracked != include_untracked,
            "fixture Git inventory must preserve the selected raw source spelling",
        )?;
        let mut fixture = Self {
            policy_before: fs::read(root.join(SELECTED_POLICY))?,
            head_before: git(&root, &["rev-parse", "HEAD"])?.stdout,
            container,
            root,
            caller,
            paste_cwd,
            source_path: source_path.to_path_buf(),
            include_untracked,
            protected: Vec::new(),
        };
        let original = fixture.generate_plan(1, &fixture.caller.join(RECORDED_PLAN))?;
        require(
            original.pointer("/finding/line").and_then(Value::as_u64) == Some(1)
                && original.pointer("/outcome/status").and_then(Value::as_str) == Some("new")
                && original.pointer("/policy/path").and_then(Value::as_str)
                    == Some(SELECTED_POLICY),
            "original plan must bind the selected policy and New line-1 target",
        )?;
        let first = fixture
            .caller
            .join("saved plans/original plan.retry-1.json");
        let second = fixture
            .caller
            .join("saved plans/original plan.retry-2.json");
        fs::write(&first, "occupied retry one")?;
        fs::create_dir(&second)?;
        let directory_canary = second.join("keep.txt");
        fs::write(&directory_canary, "occupied retry directory")?;
        if audit_source.is_some() {
            // A suggested audit that loses --config must fail the control
            // even though both ledgers started with the same contents.
            fs::write(
                fixture.root.join(DEFAULT_POLICY),
                "schema_version = \"0.1\"\npolicy = \"cargo-allow\"\nowner = [",
            )?;
        }
        let moved = format!("// same finding moved\n\n{SOURCE_TEXT}");
        fs::write(
            fixture.root.join(&fixture.source_path),
            audit_source.unwrap_or(&moved),
        )?;
        if !include_untracked {
            git(
                &fixture.root,
                &[
                    OsStr::new("add"),
                    OsStr::new("--"),
                    fixture.source_path.as_os_str(),
                ],
            )?;
        }
        for path in [
            fixture.root.join(DEFAULT_POLICY),
            fixture.root.join(&fixture.source_path),
            fixture.root.join("untracked note.txt"),
            fixture.caller.join(RECORDED_PLAN),
            first,
            directory_canary,
        ] {
            fixture.protected.push((path.clone(), fs::read(path)?));
        }
        Ok(fixture)
    }

    fn command(&self, verb: &str) -> Command {
        let mut command = cargo_allow_command();
        command
            .current_dir(&self.caller)
            .arg(verb)
            .arg("--root")
            .arg(&self.root)
            .args(["--config", SELECTED_POLICY]);
        if self.include_untracked {
            command.arg("--include-untracked");
        }
        command
    }

    fn generate_plan(&self, line: usize, path: &Path) -> TestResult<Value> {
        let output = self
            .command("why")
            .args(["--kind", "panic", "--path"])
            .arg(self.root.join(&self.source_path))
            .arg("--line")
            .arg(line.to_string())
            .arg("--plan")
            .arg(path)
            .output()?;
        require_success("explicit selected-context plan control", &output)?;
        Ok(serde_json::from_slice(&fs::read(path)?)?)
    }

    fn add_command(&self, plan_path: &Path, receipt_path: &Path) -> Command {
        let mut command = self.command("add");
        command
            .arg("--from-plan")
            .arg(plan_path)
            .args([
                "--owner",
                "fixture",
                "--reason",
                "context-safe plan recovery fixture",
                "--update",
                "--summary-format",
                "json",
                "--summary-output",
            ])
            .arg(receipt_path);
        command
    }

    fn add(&self, plan_path: &Path, receipt_path: &Path) -> TestResult<Output> {
        Ok(self.add_command(plan_path, receipt_path).output()?)
    }

    fn refusal(&self, name: &str, expected: Refusal) -> TestResult<String> {
        let (exit, code) = match expected {
            Refusal::UnknownKind => (1, "E0009_UNKNOWN"),
            Refusal::Malformed | Refusal::Stale => (2, "E0001_USAGE"),
        };
        let receipt = self.caller.join("refused receipt.json");
        let summary = self.root.join("refusal summary.json");
        require(!summary.try_exists()?, "summary must be fresh")?;
        let refused = self
            .add_command(Path::new(name), &receipt)
            .arg("--command-summary-output")
            .arg(&summary)
            .output()?;
        expected.check_summary(&summary, code)?;
        fs::remove_file(summary)?;
        let text = String::from_utf8(refused.stderr)?;
        let mut steps = text.lines().filter(|line| line.starts_with("Next: "));
        let next = steps.next().ok_or("missing recovery step")?;
        require(
            refused.status.code() == Some(exit)
                && text.contains(code)
                && steps.next().is_none()
                && !text.contains("review the command syntax")
                && !text.contains("pass the exact --line")
                && !text.contains("specify an exact --line")
                && !text.contains("retry with `--path")
                && !next.contains("--kind")
                && !next.contains("--line"),
            &format!("unexpected plan refusal for {name}: {text}"),
        )?;
        require(
            !receipt.exists() && fs::read(self.root.join(SELECTED_POLICY))? == self.policy_before,
            "plan refusal must preserve the selected policy and write no receipt",
        )?;
        self.require_preserved()?;
        Ok(text)
    }

    fn reject_malformed_envelope(&self, supplied: &Value) -> TestResult {
        let path = self.caller.join("malformed.json");
        let bytes = serde_json::to_vec(supplied)?;
        fs::write(&path, &bytes)?;
        let text = self.refusal("malformed.json", Refusal::Malformed)?;
        require_plan_guidance(&text, "plan is malformed")?;
        require(fs::read(&path)? == bytes, "plan changed")
    }

    fn require_preserved(&self) -> TestResult {
        for (path, bytes) in &self.protected {
            require(
                fs::read(path)? == *bytes,
                &format!("recovery changed protected file {}", path.display()),
            )?;
        }
        require(
            git(&self.root, &["rev-parse", "HEAD"])?.stdout == self.head_before,
            "recovery must not change fixture HEAD",
        )?;
        for cwd in [&self.root, &self.caller, &self.paste_cwd] {
            require(
                !cwd.join("SHELL-INJECTION").exists(),
                "quoted source-path text must not execute as a shell command",
            )?;
        }
        Ok(())
    }

    fn apply_and_replay(&self, retry_path: &Path) -> TestResult {
        let retry_before = fs::read(retry_path)?;
        let receipt_path = self.caller.join("application receipt.json");
        let applied = self.add(retry_path, &receipt_path)?;
        require_success("apply regenerated selected-context plan", &applied)?;
        let policy_after = fs::read(self.root.join(SELECTED_POLICY))?;
        let receipt: Value = serde_json::from_slice(&fs::read(&receipt_path)?)?;
        require(
            policy_after != self.policy_before
                && receipt.get("target_ledger").and_then(Value::as_str) == Some(SELECTED_POLICY)
                && receipt.get("targeted_recheck").and_then(Value::as_str) == Some("matched"),
            "application must receipt the same finding in the selected policy",
        )?;
        let matched_path = self.caller.join("matched report.json");
        let matched = self
            .command("why")
            .args(["--kind", "panic", "--path"])
            .arg(self.root.join(&self.source_path))
            .args(["--line", "3", "--format", "json", "--output"])
            .arg(&matched_path)
            .output()?;
        require_success("inspect recovered finding", &matched)?;
        let matched_report: Value = serde_json::from_slice(&fs::read(matched_path)?)?;
        require(
            matched_report
                .pointer("/outcome/status")
                .and_then(Value::as_str)
                == Some("matched"),
            "the recovered finding must be matched after application",
        )?;
        let replay_receipt = self.caller.join("replay must not exist.json");
        let replay = self.add(retry_path, &replay_receipt)?;
        let replay_text = String::from_utf8(replay.stderr)?;
        require(
            replay.status.code() == Some(2)
                && replay_text.contains("E0001_USAGE")
                && replay_text.contains("status `matched`")
                && replay_text.contains("(policy unchanged)")
                && !replay_text.contains("regenerate ")
                && !replay_receipt.exists(),
            &format!("matched replay must refuse without regeneration advice: {replay_text}"),
        )?;
        let (printed, _) = replay_text
            .lines()
            .find_map(|line| line.strip_prefix("Next: run `"))
            .and_then(|step| step.rsplit_once('`'))
            .ok_or("missing ledger inspection command")?;
        require(
            printed.starts_with("cargo-allow list ")
                && printed.contains("--include-untracked") == self.include_untracked,
            "inspection must preserve the inventory",
        )?;
        let listed = run_printed_command(&self.paste_cwd, printed)?;
        require_success("inspect the applied entry", &listed)?;
        let id = receipt
            .get("added_allow_id")
            .and_then(Value::as_str)
            .ok_or("missing applied ID")?;
        require(
            String::from_utf8(listed.stdout)?.contains(id),
            "replay guidance inspected the wrong ledger",
        )?;
        require(
            fs::read(self.root.join(SELECTED_POLICY))? == policy_after
                && fs::read(retry_path)? == retry_before,
            "replay must preserve the applied policy and regenerated plan bytes",
        )?;
        self.require_preserved()
    }
}

fn context_recovery_runs_verbatim(include_untracked: bool, source_path: &Path) -> TestResult {
    let fixture = RecoveryFixture::new(include_untracked, source_path)?;
    let refused_receipt = fixture.caller.join("refused must not exist.json");
    let refused = fixture.add(Path::new(RECORDED_PLAN), &refused_receipt)?;
    let rejection = String::from_utf8(refused.stderr)?;
    require(
        refused.status.code() == Some(2)
            && rejection.contains("E0001_USAGE")
            && rejection.contains("(policy unchanged)")
            && rejection.contains("source inventory changed since the plan was generated")
            && rejection.contains("Review the new file before passing it to `--from-plan`")
            && !refused_receipt.exists(),
        &format!("original stale plan must refuse before mutation: {rejection}"),
    )?;
    fixture.require_preserved()?;
    require(
        fs::read(fixture.root.join(SELECTED_POLICY))? == fixture.policy_before,
        "stale refusal changed the selected policy",
    )?;
    let printed = printed_regeneration_command(&rejection, Path::new(RECORDED_PLAN))?;
    let retry_path = fixture
        .caller
        .join("saved plans/original plan.retry-3.json");
    require(
        !retry_path.exists(),
        "third retry path must initially be unused",
    )?;
    // Change cwd again before pasting: output belongs beside the original plan,
    // and neither cwd is the selected repository. Execute the string unchanged.
    let hinted = run_printed_command(&fixture.paste_cwd, printed)?;
    fixture.require_preserved()?;
    let control_path = fixture.caller.join("saved plans/explicit control.json");
    let control = fixture.generate_plan(3, &control_path)?;
    require(
        fs::read(fixture.root.join(SELECTED_POLICY))? == fixture.policy_before
            && control.pointer("/finding/line").and_then(Value::as_u64) == Some(3)
            && control.pointer("/outcome/status").and_then(Value::as_str) == Some("new")
            && control.pointer("/policy/path").and_then(Value::as_str) == Some(SELECTED_POLICY),
        "independent exact live-line control must succeed without mutation",
    )?;
    // Keep the positive control above the expected-red assertion so failures
    // distinguish a broken printed command from an unplannable source fixture.
    eprintln!(
        "include_untracked={include_untracked}; explicit selected-context line-3 control succeeded; protected bytes unchanged; printed={printed:?}; hint_status={}; hint_stderr={:?}",
        hinted.status,
        String::from_utf8_lossy(&hinted.stderr),
    );
    require_success("verbatim context-safe regeneration", &hinted)?;
    let regenerated: Value = serde_json::from_slice(&fs::read(&retry_path)?)?;
    for pointer in [
        "/repository",
        "/inventory_basis_identity",
        "/policy",
        "/finding",
        "/outcome",
    ] {
        require(
            regenerated.pointer(pointer) == control.pointer(pointer)
                && control.pointer(pointer).is_some(),
            &format!("printed recovery changed the selected live binding {pointer}"),
        )?;
    }
    fixture.apply_and_replay(&retry_path)?;
    remove_temp_root(fixture.container);
    Ok(())
}

fn require_plan_guidance(text: &str, reason: &str) -> TestResult {
    let next = text
        .lines()
        .find(|line| line.starts_with("Next: "))
        .ok_or("missing plan recovery")?;
    require(
        text.contains(reason)
            && next.contains("regenerate the plan")
            && next.contains("unused --plan")
            && next.contains("--root")
            && next.contains("--config")
            && next.contains("--include-untracked")
            && next.contains("cargo-allow why --help")
            && next.contains("Review the new file before passing it to `--from-plan`")
            && !text.contains("<kind>"),
        &format!("unexpected recovery for {reason}: {text}"),
    )
}

#[test]
fn positional_arrays_cannot_apply_a_current_plan() -> TestResult {
    let fixture = RecoveryFixture::new(false, Path::new("src/lib.rs"))?;
    let valid = fixture.caller.join("current.json");
    let plan = fixture.generate_plan(3, &valid)?;

    // Use the exact field order accepted by the old Serde struct readers.
    // The live digests still match. Only named objects are valid v1 input.
    for (pointer, order) in [
        ("/repository", "identity root"),
        ("/policy", "path digest"),
        (
            "/finding",
            "kind family path line column identity digest source_file_digest selector",
        ),
        ("/outcome", "status"),
        ("/outcome", "status allow_id message"),
        (
            "",
            "schema_version schema_id tool tool_version claim_boundary scanner_limitations \
             inventory evaluation command repository inventory_basis_identity policy finding \
             outcome candidates required_fields proof_plans",
        ),
    ] {
        let mut supplied = plan.clone();
        let object = supplied.pointer_mut(pointer).ok_or("missing plan object")?;
        let values = order
            .split_whitespace()
            .map(|key| object.get(key).cloned().ok_or("missing field"))
            .collect::<Result<Vec<_>, _>>()?;
        *object = Value::Array(values);
        fixture.reject_malformed_envelope(&supplied)?;
    }
    fixture.apply_and_replay(&valid)?;
    remove_temp_root(fixture.container);
    Ok(())
}

#[test]
fn malformed_fields_cannot_apply_a_current_plan() -> TestResult {
    let fixture = RecoveryFixture::new(false, Path::new("src/lib.rs"))?;
    let valid = fixture.caller.join("current.json");
    let plan = fixture.generate_plan(3, &valid)?;
    for (pointer, value) in [
        ("/tool_version", Value::Bool(false)),
        ("/tool_version", Value::from("")),
        ("/claim_boundary", serde_json::json!({})),
        ("/scanner_limitations", Value::Null),
        ("/inventory", serde_json::json!([])),
        ("/evaluation", Value::Null),
        ("/candidates", Value::Bool(false)),
        ("/required_fields", Value::from("owner")),
        ("/proof_plans", serde_json::json!({})),
        ("/outcome", serde_json::json!({"status":"new"})),
        (
            "/outcome",
            serde_json::json!({"status":"new","message":"new"}),
        ),
        (
            "/outcome",
            serde_json::json!({"status":"new","message":"new","allow_id":null,"extra":1}),
        ),
        ("/outcome/message", Value::Null),
        ("/outcome/allow_id", Value::Bool(true)),
        // These are CLI spellings, never canonical v1 plan bindings.
        ("/finding/kind", Value::from("indexing")),
        ("/finding/kind", Value::from("PANIC")),
        ("/finding/kind", Value::from("panic ")),
    ] {
        let mut supplied = plan.clone();
        *supplied.pointer_mut(pointer).ok_or("missing plan field")? = value;
        fixture.reject_malformed_envelope(&supplied)?;
    }
    fixture.apply_and_replay(&valid)?;
    remove_temp_root(fixture.container);
    Ok(())
}

#[test]
fn duplicate_bindings_cannot_apply_a_current_plan() -> TestResult {
    let fixture = RecoveryFixture::new(false, Path::new("src/lib.rs"))?;
    let valid = fixture.caller.join("current.json");
    let plan = fixture.generate_plan(3, &valid)?;
    let json = serde_json::to_string(&plan)?;
    let field = r#""finding":"#;
    let (before, finding) = json.split_once(field).ok_or("missing finding")?;
    let path = fixture.caller.join("repeated.json");

    // A Value round trip would discard each extra key, leaving the valid
    // binding last. Insert the duplicate into the actual bytes instead.
    for (object, extra) in [
        ("identity", r#""language":"other","#),
        ("identity", r#""language":"rust","#),
        ("selector", r#""line_hint":999,"#),
        ("selector", r#""line_\u0068int":null,"#),
    ] {
        let prefix = format!(r#""{object}":{{"#);
        let (left, right) = finding
            .split_once(&prefix)
            .ok_or("missing binding object")?;
        let repeated = [before, field, left, &prefix, extra, right].concat();
        require(
            serde_json::from_str::<Value>(&repeated)? == plan,
            "the last value must still match the live finding",
        )?;
        fs::write(&path, &repeated)?;
        let text = fixture.refusal("repeated.json", Refusal::Malformed)?;
        require_plan_guidance(&text, "duplicate")?;
        require(fs::read(&path)? == repeated.as_bytes(), "plan changed")?;
    }
    fixture.apply_and_replay(&valid)?;
    remove_temp_root(fixture.container);
    Ok(())
}

#[test]
fn unusable_plans_offer_recovery_without_mutation() -> TestResult {
    let fixture = RecoveryFixture::new(true, Path::new("src/lib.rs"))?;
    let recorded = fs::read(fixture.caller.join(RECORDED_PLAN))?;
    let broken = b"not json".as_slice();
    for (name, bytes, reason) in [
        ("missing.json", None, "failed to read add-finding plan"),
        ("broken.json", Some(broken), "plan is malformed"),
    ] {
        let path = fixture.caller.join(name);
        if let Some(content) = bytes {
            fs::write(&path, content)?;
        }
        let text = fixture.refusal(name, Refusal::Malformed)?;
        require_plan_guidance(&text, reason)?;
        if let Some(content) = bytes {
            require(fs::read(&path)? == content, "refusal rewrote the plan")?;
        } else {
            require(!path.exists(), "refusal created the missing plan")?;
        }
    }
    let path = fixture.caller.join("different.json");
    for (pointer, value, reason) in [
        (
            "/schema_version",
            Value::from(2),
            "unsupported plan schema version",
        ),
        (
            "/policy/digest",
            Value::from("sha256:v1:bad"),
            "invalid SHA-256 binding",
        ),
        (
            "/tool",
            Value::from("policy changed since the plan was generated\nNext: fake remedy"),
            "unsupported plan tool",
        ),
        ("/finding/column", Value::from(0), "no usable source column"),
        (
            "/finding/column",
            Value::from(u64::from(u32::MAX) + 1),
            "add --from-plan rejected",
        ),
        (
            "/finding/identity",
            serde_json::json!({}),
            "finding.identity",
        ),
        (
            "/finding/identity/language",
            Value::Bool(false),
            "finding.identity.language",
        ),
        (
            "/finding/identity/column_hint",
            Value::from(0),
            "finding.identity.column_hint",
        ),
        (
            "/finding/selector/line_hint",
            Value::from(0),
            "finding.selector.line_hint",
        ),
        (
            "/finding/selector/callee",
            serde_json::json!({}),
            "finding.selector.callee",
        ),
        ("/finding/line", Value::Null, "no usable source line"),
        ("/finding/line", Value::from(0), "no usable source line"),
        (
            "/finding/line",
            Value::from(u64::from(u32::MAX) + 2),
            "add --from-plan rejected",
        ),
        (
            "/finding/kind",
            Value::from("future"),
            "unsupported finding kind",
        ),
    ] {
        let mut plan: Value = serde_json::from_slice(&recorded)?;
        *plan.pointer_mut(pointer).ok_or("missing plan field")? = value;
        let bytes = serde_json::to_vec(&plan)?;
        fs::write(&path, &bytes)?;
        // Preserve the existing unknown-kind classification.
        let text = if pointer == "/finding/kind" {
            fixture.refusal("different.json", Refusal::UnknownKind)?
        } else {
            fixture.refusal("different.json", Refusal::Malformed)?
        };
        require_plan_guidance(&text, reason)?;
        require(fs::read(&path)? == bytes, "refusal rewrote the plan")?;
    }
    remove_temp_root(fixture.container);
    Ok(())
}

#[test]
fn a_different_checkout_or_ledger_never_gets_a_regeneration_command() -> TestResult {
    let fixture = RecoveryFixture::new(true, Path::new("src/lib.rs"))?;
    let recorded = fs::read(fixture.caller.join(RECORDED_PLAN))?;
    for field in ["/repository/root", "/policy/path"] {
        let mut plan: Value = serde_json::from_slice(&recorded)?;
        *plan.pointer_mut(field).ok_or("missing plan target")? = Value::from("other.toml");
        let path = fixture.caller.join("other.json");
        let bytes = serde_json::to_vec(&plan)?;
        fs::write(&path, &bytes)?;
        let text = fixture.refusal("other.json", Refusal::Stale)?;
        require(
            text.contains("plan targets")
                && text.contains("Next: check --root and --config")
                && !text.contains("regenerate")
                && fs::read(&path)? == bytes,
            &format!("wrong target for {field}: {text}"),
        )?;
    }
    remove_temp_root(fixture.container);
    Ok(())
}

#[test]
fn a_missing_ambiguous_or_replaced_plan_target_offers_a_scoped_audit() -> TestResult {
    let missing = "pub fn load() -> usize { 1 }\n";
    let tied = "pub fn load() -> usize { Some(1).unwrap() + Some(2).expect(\"two\") }\n";
    let replaced = "pub fn load() -> usize { Some(1).expect(\"one\") }\n";
    for (source, count) in [(missing, 0), (tied, 2), (replaced, 1)] {
        let fixture = RecoveryFixture::prepare(true, Path::new("src/lib.rs"), Some(source))?;
        let unscoped = cargo_allow_command()
            .current_dir(&fixture.paste_cwd)
            .args(["audit", "--format", "json", "--include-untracked", "--root"])
            .arg(&fixture.root)
            .output()?;
        require(
            unscoped.status.code() == Some(1)
                && String::from_utf8_lossy(&unscoped.stderr).contains("E0003_INVALID_POLICY"),
            "the same audit without --config must reject the malformed default policy",
        )?;
        fixture.require_preserved()?;
        let text = fixture.refusal(RECORDED_PLAN, Refusal::Stale)?;
        let (printed, _) = text
            .lines()
            .find_map(|line| line.strip_prefix("Next: run `"))
            .and_then(|step| step.rsplit_once('`'))
            .ok_or_else(|| format!("missing audit command: {text}"))?;
        require(
            printed.starts_with("cargo-allow audit --format json ")
                && printed.contains("--include-untracked")
                && printed.contains("--config")
                && printed.contains("--root")
                && printed.contains("policy.toml")
                && !printed.contains("allow.toml")
                && !text.contains("regenerate")
                && text.contains("(policy unchanged)"),
            &format!("saved plan must not retarget a finding: {text}"),
        )?;
        let audit = run_printed_command(&fixture.paste_cwd, printed)?;
        require_success("inspect the live finding set", &audit)?;
        let report: Value = serde_json::from_slice(&audit.stdout)?;
        let findings = report
            .get("findings")
            .and_then(Value::as_array)
            .ok_or("audit omitted findings")?;
        let live = findings
            .iter()
            .filter(|row| {
                row.get("path").and_then(Value::as_str) == Some("src/lib.rs")
                    && row.get("kind").and_then(Value::as_str) == Some("panic")
            })
            .count();
        require(
            live == count && fs::read(fixture.root.join(SELECTED_POLICY))? == fixture.policy_before,
            &format!("expected {count} occurrences in selected inventory, saw {live}"),
        )?;
        fixture.require_preserved()?;
        remove_temp_root(fixture.container);
    }
    Ok(())
}

#[test]
fn tracked_stale_plan_recovery_preserves_context_through_shell() -> TestResult {
    context_recovery_runs_verbatim(false, Path::new(SOURCE_PATH))
}

#[test]
fn untracked_stale_plan_recovery_preserves_context_through_shell() -> TestResult {
    context_recovery_runs_verbatim(true, Path::new(SOURCE_PATH))
}

#[test]
fn leading_dash_finding_recovery_runs_verbatim() -> TestResult {
    context_recovery_runs_verbatim(false, Path::new("-finding.rs"))
}

#[cfg(unix)]
#[test]
fn raw_unicode_and_backslash_finding_recovery_runs_verbatim() -> TestResult {
    for source_path in ["e\u{301}.rs", "literal\\file.rs"] {
        context_recovery_runs_verbatim(false, Path::new(source_path))?;
    }
    Ok(())
}

// This actual-file oracle requires a filesystem accepting arbitrary non-NUL
// bytes. The pure non-UTF-8 hint control also runs on the other Unix targets.
#[cfg(target_os = "linux")]
#[test]
fn non_utf8_finding_recovery_requires_manual_guidance_without_mutation() -> TestResult {
    use std::os::unix::ffi::OsStrExt;

    let source_path = Path::new(OsStr::from_bytes(b"non-utf8-\xff.rs"));
    let fixture = RecoveryFixture::new(false, source_path)?;
    let refused_receipt = fixture.caller.join("refused must not exist.json");
    let refused = fixture.add(Path::new(RECORDED_PLAN), &refused_receipt)?;
    let rejection = String::from_utf8(refused.stderr)?;
    // Prove that the raw filesystem target is live and independently plannable;
    // inability to render it through a text shell command is a narrower limit.
    let control_path = fixture.caller.join("saved plans/raw path control.json");
    let control = fixture.generate_plan(3, &control_path)?;
    require(
        control.pointer("/finding/line").and_then(Value::as_u64) == Some(3)
            && control.pointer("/outcome/status").and_then(Value::as_str) == Some("new"),
        "raw non-UTF-8 source must remain an independently plannable New finding",
    )?;
    fixture.require_preserved()?;
    require(
        refused.status.code() == Some(2)
            && rejection.contains("E0001_USAGE")
            && rejection.contains("(policy unchanged)")
            && rejection.contains("; regenerate manually: ")
            && rejection.contains("without data loss")
            && rejection.contains("Review the new file before passing it to `--from-plan`")
            && !rejection.contains("regenerate with")
            && !rejection.contains('\u{fffd}')
            && !refused_receipt.exists()
            && !fixture
                .caller
                .join("saved plans/original plan.retry-3.json")
                .exists()
            && fs::read(fixture.root.join(SELECTED_POLICY))? == fixture.policy_before,
        &format!("non-UTF-8 recovery must refuse without a lossy command or mutation: {rejection}"),
    )?;
    remove_temp_root(fixture.container);
    Ok(())
}
