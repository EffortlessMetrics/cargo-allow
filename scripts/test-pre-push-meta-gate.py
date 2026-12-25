#!/usr/bin/env python3
"""Exercise the local gate offline with a real Git base and recorded tool calls."""

import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]
SCRIPT = "pre-push-meta-gate.sh"
REPOSITORY_ENV = (
    "GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY", "GIT_ALTERNATE_OBJECT_DIRECTORIES", "GIT_CONFIG",
    "GIT_CONFIG_PARAMETERS", "GIT_CONFIG_COUNT", "GIT_IMPLICIT_WORK_TREE",
    "GIT_GRAFT_FILE", "GIT_NO_REPLACE_OBJECTS", "GIT_REPLACE_REF_BASE",
    "GIT_PREFIX", "GIT_SHALLOW_FILE",
)
TOOL = r"""#!/usr/bin/env bash
set -eu
for key in @REPOSITORY_ENV@; do
  [[ -z "${!key+x}" ]] || exit 19
done
if [[ "${0##*/}" == rustc ]]; then
  echo "rustc local"
  exit "${RUSTC_STATUS:-0}"
fi
[[ "$CARGO_NET_OFFLINE" == true && "$RUSTUP_AUTO_INSTALL" == 0 ]]
[[ -z "${CARGO_ALLOW_ROOT:-}${CARGO_ALLOW_CONFIG:-}${CARGO_ALLOW_MODE:-}${CARGO_ALLOW_QUIET:-}" ]]
if [[ -n "${GATE_FIXTURE_SUITE:-}" ]]; then
  [[ "$#" -eq 5 && "$5" == "--test=$GATE_FIXTURE_SUITE" ]]
fi
echo "${0##*/} $*" >> calls
if [[ "$(wc -l < calls)" -eq "${FAIL_AT:-0}" ]]; then
  echo "deliberate failure" >&2
  exit 17
fi
if [[ "$1" == doc ]]; then
  [[ "$RUSTDOCFLAGS" == "-D warnings" ]]
fi
if [[ "$1" == test ]]; then
  echo "test result: ok. ${COUNT:-1} passed"
fi
""".replace("@REPOSITORY_ENV@", " ".join(REPOSITORY_ENV))


class PinnedActionlint(unittest.TestCase):
    """Exercise the actual offline and download paths with no network."""

    def setUp(self):
        temp = tempfile.TemporaryDirectory(prefix="syntax gate ")
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.marker = self.root / "used-unverified-input"
        self.env = {
            **os.environ,
            "ACTIONLINT_BIN": "",
            "SKIP_EVALUATE": "1",
            "PATH": str(self.root) + os.pathsep + os.environ["PATH"],
            "MARKER": str(self.marker),
            "TMPDIR": str(self.root),
        }
        self.stub("uname", 'case "$1" in -s) echo Linux;; -m) echo x86_64;; *) exit 25;; esac')
        self.stub("curl", 'exit 24')
        self.stub("tar", 'touch "$MARKER"')

    def stub(self, name, command):
        path = self.root / name
        path.write_text("#!/bin/sh\nset -eu\n" + command + "\n", encoding="utf-8")
        path.chmod(0o755)
        return str(path)

    def assert_refused(self, artifact):
        result = subprocess.run(
            ["bash", str(ROOT / "scripts/check-workflow-syntax.sh")],
            cwd=self.root, env=self.env, text=True, capture_output=True, check=False,
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("SHA-256 mismatch for " + artifact, result.stderr)
        self.assertFalse(self.marker.exists(), "no extraction or version probe before verification")

    def test_changed_offline_binary_is_refused_before_execution(self):
        self.env["ACTIONLINT_BIN"] = self.stub("offline binary", 'touch "$MARKER"')
        self.assert_refused("actionlint")

    def test_changed_archive_is_refused_before_extraction(self):
        self.stub("curl", 'while [ "$1" != "-o" ]; do shift; done\nprintf changed > "$2"')
        self.assert_refused("actionlint_1.7.12_linux_amd64.tar.gz")


class LocalGate(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(prefix="local gate ")
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.scripts = self.root / "scripts"
        self.scripts.mkdir()
        shutil.copyfile(ROOT / "scripts" / SCRIPT, self.scripts / SCRIPT)
        self.env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        self.env.pop("ACTIONLINT_BIN", None)
        self.env.update(GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1")
        self.env["PATH"] = str(self.scripts) + os.pathsep + self.env["PATH"]
        for name in ("ROOT", "CONFIG", "MODE", "QUIET"):
            self.env["CARGO_ALLOW_" + name] = "foreign"
        for name in ("cargo", "rustc", "python3", "check-workflow-syntax.sh"):
            (self.scripts / name).write_text(TOOL, encoding="utf-8")
            (self.scripts / name).chmod(0o755)
        self.git("init", "--template=", "-q")
        self.git("-c", "user.name=Test", "-c", "user.email=test@example.invalid",
                 "-c", "commit.gpgSign=false", "commit", "-qm", "base", "--allow-empty")
        self.base = self.git("rev-parse", "HEAD")

    def git(self, *args):
        return subprocess.check_output(
            ["git", *args], cwd=self.root, env=self.env, text=True
        ).strip()

    def gate(self, *, base=True, **env):
        if base:
            self.git("update-ref", "refs/remotes/origin/main", self.base)
        record = self.root / "calls"
        record.write_text("", encoding="utf-8")
        result = subprocess.run(
            ["bash", SCRIPT], cwd=self.scripts, env={**self.env, **env},
            capture_output=True, text=True, timeout=15,
        )
        return result, record.read_text(encoding="utf-8").splitlines()

    def test_offline_mirrors_and_pinned_base(self):
        result, calls = self.gate()
        self.assertEqual(result.returncode, 0, result)
        self.assertIn(self.base, result.stdout)
        self.assertEqual(len(calls), 12)
        ci = (ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8")
        ci = " ".join(ci.replace("\\\n", " ").split())
        for i in (0, 1, 2, 4, 8, 9, 10):
            self.assertIn(calls[i], ci)
        self.assertIn("min-version-drift check --root . --format json", calls[3])
        self.assertIn("--mode baseline", calls[4])
        self.assertIn("--test source_tree_invariant", calls[5])
        self.assertIn("--bins --locked workflow_construction", calls[6])
        self.assertIn("--bins --locked release_identity_denominator_tests", calls[7])
        self.assertEqual("python3 scripts/test-ci-proof-route.py", calls[8])
        self.assertIn("clippy --locked --all-targets", calls[9])
        self.assertIn(f"diff --base {self.base} --format markdown --require-change-note", calls[11])
        for call in calls:
            if call.startswith(("cargo run ", "cargo test ")):
                self.assertIn("--locked", call)

    def test_stops_at_first_failure_and_preserves_diagnostic_and_status(self):
        for step in range(1, 13):
            with self.subTest(step=step):
                result, calls = self.gate(FAIL_AT=str(step))
                self.assertEqual(result.returncode, 17, result)
                self.assertEqual(len(calls), step)
                self.assertIn("deliberate failure", result.stderr)
                self.assertIn("Failed: ", result.stderr)
                self.assertIn("Reproduce: " + calls[-1], result.stderr)
                self.assertNotIn("Local checks passed", result.stdout)

    def test_inherited_repository_does_not_redirect_the_gate(self):
        foreign = self.root / "foreign checkout"
        for overrides in (
            {"GIT_INDEX_FILE": str(foreign / "index")},
            {
                **dict.fromkeys(REPOSITORY_ENV, "unexpected"),
                "GIT_DIR": str(foreign / ".git"),
                "GIT_WORK_TREE": str(foreign),
                "GIT_INDEX_FILE": str(foreign / "index"),
                "GIT_COMMON_DIR": str(foreign / ".git"),
                "GIT_OBJECT_DIRECTORY": str(foreign / "objects"),
                "GIT_ALTERNATE_OBJECT_DIRECTORIES": str(foreign / "objects"),
            },
        ):
            with self.subTest(keys=list(overrides)):
                result, calls = self.gate(**overrides)
                self.assertEqual(result.returncode, 0, result)
                self.assertIn(self.base, result.stdout)
                self.assertEqual(len(calls), 12)
                self.assertFalse(foreign.exists())

    @unittest.skipUnless(shutil.which("just"), "Just is optional for contributors")
    def test_test_recipes_isolate_all_four_cargo_invocations(self):
        shutil.copyfile(ROOT / "justfile", self.root / "justfile")
        redirects = dict.fromkeys(REPOSITORY_ENV, "foreign checkout")
        result = subprocess.run(
            ["just", "test-fast", "test-contract", "test"], cwd=self.root,
            env={**self.env, **redirects, "CARGO_NET_OFFLINE": "true", "RUSTUP_AUTO_INSTALL": "0"},
            capture_output=True, text=True, timeout=15,
        )
        self.assertEqual(result.returncode, 0, result)
        self.assertEqual((self.root / "calls").read_text(encoding="utf-8").splitlines(), [
            "cargo test -p cargo-allow --bins --locked",
            "cargo test -p cargo-allow --tests --locked",
            "cargo test --workspace --locked",
            "cargo test --doc --workspace",
        ])

    @unittest.skipUnless(shutil.which("just"), "Just is optional for contributors")
    def test_one_suite_is_isolated_and_reaches_cargo_as_one_argument(self):
        shutil.copyfile(ROOT / "justfile", self.root / "justfile")
        suite = "one suite's name"
        result = subprocess.run(
            ["just", "test-one", suite], cwd=self.root,
            env={**self.env, **dict.fromkeys(REPOSITORY_ENV, "foreign"),
                 "CARGO_NET_OFFLINE": "true", "RUSTUP_AUTO_INSTALL": "0",
                 "GATE_FIXTURE_SUITE": suite},
            capture_output=True, text=True, timeout=15,
        )
        self.assertEqual(result.returncode, 0, result)
        self.assertEqual((self.root / "calls").read_text(encoding="utf-8").splitlines(), [
            f"cargo test -p cargo-allow --locked --test={suite}",
        ])

    @unittest.skipUnless(shutil.which("just"), "Just is optional for contributors")
    def test_ci_uses_one_checkout_through_the_final_reports(self):
        shutil.copyfile(ROOT / "justfile", self.root / "justfile")
        expected = [
            "cargo fmt --all --check",
            "cargo clippy --workspace --all-targets -- -D warnings",
            "cargo test -p cargo-allow --bins --locked",
            "cargo test -p cargo-allow --tests --locked",
            "cargo test --workspace --locked",
            "cargo test --doc --workspace",
            "cargo doc --workspace --no-deps",
            "cargo run -p cargo-allow -- audit --format json --output target/cargo-allow/audit.json",
            "cargo run -p cargo-allow -- check --mode no-new --format markdown "
            "--receipt target/cargo-allow/check.receipt.json --output target/cargo-allow/check.md",
        ]
        for fail_at in (0, len(expected)):
            with self.subTest(fail_at=fail_at):
                record = self.root / "calls"
                record.write_text("", encoding="utf-8")
                result = subprocess.run(
                    ["just", "ci"], cwd=self.scripts,
                    env={**self.env, **dict.fromkeys(REPOSITORY_ENV, "foreign"),
                         "CARGO_NET_OFFLINE": "true", "RUSTUP_AUTO_INSTALL": "0",
                         "FAIL_AT": str(fail_at)},
                    capture_output=True, text=True, timeout=15,
                )
                self.assertEqual(result.returncode, 17 if fail_at else 0, result.stderr)
                self.assertEqual(record.read_text(encoding="utf-8").splitlines(), expected)

    @unittest.skipUnless(shutil.which("just"), "Just is optional for contributors")
    def test_standalone_audit_and_check_keep_the_callers_selection(self):
        shutil.copyfile(ROOT / "justfile", self.root / "justfile")
        (self.scripts / "cargo").write_text(
            "#!/usr/bin/env bash\n"
            'set -eu\n'
            '[[ "$GIT_INDEX_FILE" == alternate && "$CARGO_ALLOW_ROOT" == foreign ]]\n'
            '[[ "$CARGO_ALLOW_CONFIG" == foreign && "$CARGO_ALLOW_MODE" == foreign ]]\n'
            'echo "$*" >> calls\n',
            encoding="utf-8",
        )
        result = subprocess.run(
            ["just", "audit", "check"], cwd=self.root,
            env={**self.env, "GIT_INDEX_FILE": "alternate"},
            capture_output=True, text=True, timeout=15,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((self.root / "calls").read_text(encoding="utf-8").splitlines(), [
            "run -p cargo-allow -- audit --format human",
            "run -p cargo-allow -- check --mode no-new",
        ])

    def test_missing_base_or_compiler_refuses_before_build(self):
        result, calls = self.gate(base=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("git fetch origin main", result.stderr)
        self.assertEqual(calls, [])
        result, calls = self.gate(RUSTC_STATUS="1")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("toolchain", result.stderr)
        self.assertEqual(calls, [])

    def test_empty_test_selection_is_not_success(self):
        result, calls = self.gate(COUNT="0")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("no passing tests selected", result.stderr)
        self.assertIn("source_tree_invariant", calls[-1])

    def test_explicit_syntax_mirror_failure_is_fatal(self):
        syntax = (ROOT / "scripts/check-workflow-syntax.sh").read_text(encoding="utf-8")
        self.assertIn("cargo run -q -p cargo-allow --locked -- workflow-syntax evaluate", syntax)
        result, calls = self.gate(ACTIONLINT_BIN="supplied", FAIL_AT="1")
        self.assertEqual(result.returncode, 17)
        self.assertEqual(len(calls), 1)
        self.assertIn("pregate / Check workflow syntax", result.stderr)


if __name__ == "__main__":
    unittest.main()
