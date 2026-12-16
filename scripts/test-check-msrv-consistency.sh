#!/usr/bin/env bash
# Characterization checks for scripts/check-msrv-consistency.sh.
#
# Proves the guard passes on the live repository and fails closed on each
# drift site independently.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT}"

work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT

run_expect_success() {
  local label="$1"
  shift
  if "$@" >/dev/null 2>&1; then
    printf 'ok %s\n' "${label}"
  else
    printf 'fail %s\n' "${label}" >&2
    exit 1
  fi
}

run_expect_failure() {
  local label="$1"
  shift
  if "$@" >/dev/null 2>&1; then
    printf 'fail %s (expected non-zero exit)\n' "${label}" >&2
    exit 1
  else
    printf 'ok %s\n' "${label}"
  fi
}

run_expect_success "live repository is consistent" \
  bash scripts/check-msrv-consistency.sh

# Each drift case copies the real files, corrupts exactly one, and expects a
# non-zero exit. Corrupting the workflows (rather than Cargo.toml) mirrors the
# real failure mode: an automated action bump moving off the claimed MSRV.
drift_case() {
  local label="$1" file="$2" from="$3" to="$4"
  local dir="${work}/${label// /-}"
  mkdir -p "${dir}/.github/workflows"
  cp Cargo.toml "${dir}/Cargo.toml"
  cp .github/workflows/ci.yml "${dir}/.github/workflows/ci.yml"
  cp .github/workflows/release.yml "${dir}/.github/workflows/release.yml"
  # `from` and `to` are literal fixed strings, not patterns.
  python3 - "${dir}/${file}" "${from}" "${to}" <<'PY'
import sys
path, old, new = sys.argv[1], sys.argv[2], sys.argv[3]
with open(path, encoding="utf-8") as handle:
    text = handle.read()
if old not in text:
    sys.exit(f"fixture setup failed: {old!r} not present in {path}")
with open(path, "w", encoding="utf-8") as handle:
    handle.write(text.replace(old, new, 1))
PY
  run_expect_failure "${label}" \
    env CARGO_TOML="${dir}/Cargo.toml" \
    CI_WORKFLOW="${dir}/.github/workflows/ci.yml" \
    RELEASE_WORKFLOW="${dir}/.github/workflows/release.yml" \
    bash scripts/check-msrv-consistency.sh
}

msrv="$(awk '
  /^\[workspace\.package\]/ { in_section = 1; next }
  /^\[/ { if (in_section) exit }
  in_section && /^[[:space:]]*rust-version[[:space:]]*=[[:space:]]*"/ {
    gsub(/^[[:space:]]*rust-version[[:space:]]*=[[:space:]]*"/, "")
    gsub(/".*/, "")
    print
    exit
  }
' Cargo.toml)"

drift_case "toolchain pin drift" ".github/workflows/ci.yml" \
  "dtolnay/rust-toolchain@${msrv}.0" "dtolnay/rust-toolchain@1.100.0"

drift_case "test lint toolchain value drift" ".github/workflows/ci.yml" \
  'RUSTUP_TOOLCHAIN: "1.100.0"' 'RUSTUP_TOOLCHAIN: "1.99.0"'

drift_case "unreceipted cache toolchain input" ".github/workflows/ci.yml" \
  "toolchain: ${msrv}.0" "toolchain: 1.96.0"

drift_case "missing LINT_TOOLCHAIN declaration" ".github/workflows/ci.yml" \
  'LINT_TOOLCHAIN: "1.100.0"' 'LINT_TOOLCHAIN_DISABLED: "1.100.0"'

drift_case "test job has fewer than two lint toolchain inputs" ".github/workflows/ci.yml" \
  'toolchain: ${{ env.LINT_TOOLCHAIN }}' 'toolchain: 1.100.0'

drift_case "unreceipted lint toolchain input" ".github/workflows/ci.yml" \
  'toolchain: ${{ env.LINT_TOOLCHAIN }}' 'toolchain: 1.101.0'

# A literal equal to today's pin would silently go stale on the next bump.
# Leave test unchanged so the source-tests cache input has to be checked.
drift_case "source tests cache must follow the lint pin" ".github/workflows/ci.yml" \
  'lane: release-set
          toolchain: ${{ env.LINT_TOOLCHAIN }}' \
  'lane: release-set
          toolchain: 1.100.0'

step_local="${work}/step-local-override"
mkdir -p "${step_local}/.github/workflows"
cp Cargo.toml "${step_local}/Cargo.toml"
cp .github/workflows/ci.yml "${step_local}/.github/workflows/ci.yml"
cp .github/workflows/release.yml "${step_local}/.github/workflows/release.yml"
python3 - "${step_local}/.github/workflows/ci.yml" <<'PY'
import sys

path = sys.argv[1]
with open(path, encoding="utf-8") as handle:
    text = handle.read()
old = '      RUSTUP_TOOLCHAIN: "1.100.0"\n'
# Scope the removal to the `test` job: the same pin also appears in
# package-smoke, and removing that one would leave the test job's job-level
# pin in place, so the fixture would pass for the wrong reason.
start = text.find("\n  test:\n")
if start == -1:
    sys.exit("fixture setup failed: test job missing")
import re
match = re.search(r"\n  [A-Za-z0-9_-]+:\n", text[start + 1:])
end = start + 1 + match.start() if match else len(text)
job = text[start:end]
if old not in job:
    sys.exit("fixture setup failed: test job-level RUSTUP_TOOLCHAIN missing")
text = text[:start] + job.replace(old, "", 1) + text[end:]
anchor = "      - name: cargo-allow release-set clippy (#3358)\n"
if anchor not in text:
    sys.exit("fixture setup failed: clippy step missing")
text = text.replace(
    anchor,
    anchor + '        env:\n          RUSTUP_TOOLCHAIN: "1.100.0"\n',
    1,
)
with open(path, "w", encoding="utf-8") as handle:
    handle.write(text)
PY
run_expect_failure "step-local RUSTUP_TOOLCHAIN does not pin the whole job" \
  env CARGO_TOML="${step_local}/Cargo.toml" \
  CI_WORKFLOW="${step_local}/.github/workflows/ci.yml" \
  RELEASE_WORKFLOW="${step_local}/.github/workflows/release.yml" \
  bash scripts/check-msrv-consistency.sh

lint_cache="${work}/lint-cache-drift"
mkdir -p "${lint_cache}/.github/workflows"
cp Cargo.toml "${lint_cache}/Cargo.toml"
cp .github/workflows/ci.yml "${lint_cache}/.github/workflows/ci.yml"
cp .github/workflows/release.yml "${lint_cache}/.github/workflows/release.yml"
python3 - "${lint_cache}/.github/workflows/ci.yml" <<'PY'
import sys

path = sys.argv[1]
with open(path, encoding="utf-8") as handle:
    text = handle.read()
needle = "toolchain: ${{ env.LINT_TOOLCHAIN }}"
first = text.find(needle)
second = text.find(needle, first + 1)
if second < 0:
    sys.exit("fixture setup failed: fewer than two lint toolchain inputs")
text = text[:second] + "toolchain: 1.101.0" + text[second + len(needle):]
with open(path, "w", encoding="utf-8") as handle:
    handle.write(text)
PY
run_expect_failure "unreceipted lint cache input" \
  env CARGO_TOML="${lint_cache}/Cargo.toml" \
  CI_WORKFLOW="${lint_cache}/.github/workflows/ci.yml" \
  RELEASE_WORKFLOW="${lint_cache}/.github/workflows/release.yml" \
  bash scripts/check-msrv-consistency.sh

# Removing every numeric toolchain pin must fail the positive existence
# law, not just the off-MSRV rejection (#3836 review).
all_removed="${work}/all-pins-removed"
mkdir -p "${all_removed}/.github/workflows"
cp Cargo.toml "${all_removed}/Cargo.toml"
cp .github/workflows/ci.yml "${all_removed}/.github/workflows/ci.yml"
cp .github/workflows/release.yml "${all_removed}/.github/workflows/release.yml"
python3 - "${all_removed}/.github/workflows/ci.yml" "${msrv}" <<'PY'
import re
import sys

path, msrv = sys.argv[1], sys.argv[2]
with open(path, encoding="utf-8") as handle:
    text = handle.read()
stripped, replaced = re.subn("dtolnay/rust-toolchain@[0-9][^ \\\"\n]*", "dtolnay/rust-toolchain", text)
if replaced == 0:
    sys.exit("fixture setup failed: no numeric toolchain pin was removed")
with open(path, "w", encoding="utf-8") as handle:
    handle.write(stripped)
PY
run_expect_failure "all toolchain pins removed" \
  env CARGO_TOML="${all_removed}/Cargo.toml" \
  CI_WORKFLOW="${all_removed}/.github/workflows/ci.yml" \
  RELEASE_WORKFLOW="${all_removed}/.github/workflows/release.yml" \
  bash scripts/check-msrv-consistency.sh

# A run-script string naming the action is not an installed toolchain:
# the pin must appear in a `uses:` declaration (#3836 review).
non_uses="${work}/non-uses-pin"
mkdir -p "${non_uses}/.github/workflows"
cp Cargo.toml "${non_uses}/Cargo.toml"
cp .github/workflows/ci.yml "${non_uses}/.github/workflows/ci.yml"
cp .github/workflows/release.yml "${non_uses}/.github/workflows/release.yml"
python3 - "${non_uses}/.github/workflows/ci.yml" "${msrv}" <<'PY'
import sys

path, msrv = sys.argv[1], sys.argv[2]
with open(path, encoding="utf-8") as handle:
    text = handle.read()
without_actions = []
for line in text.splitlines():
    if line.strip().startswith("- uses: dtolnay/rust-toolchain"):
        continue
    without_actions.append(line)
with open(path, "w", encoding="utf-8") as handle:
    handle.write("\n".join(without_actions) + "\n")
with open(path, "a", encoding="utf-8") as handle:
    handle.write(
        "  # mentions dtolnay/rust-toolchain@${}.0 in a run-script "
        "comment\n".format(msrv)
    )
PY
run_expect_failure "non-uses mention is not a pin" \
  env CARGO_TOML="${non_uses}/Cargo.toml" \
  CI_WORKFLOW="${non_uses}/.github/workflows/ci.yml" \
  RELEASE_WORKFLOW="${non_uses}/.github/workflows/release.yml" \
  bash scripts/check-msrv-consistency.sh

# A run-script line that merely contains `uses:` text next to the action
# name is not a declaration either (#3836 review).
run_script="${work}/run-script-mention"
mkdir -p "${run_script}/.github/workflows"
cp Cargo.toml "${run_script}/Cargo.toml"
cp .github/workflows/ci.yml "${run_script}/.github/workflows/ci.yml"
cp .github/workflows/release.yml "${run_script}/.github/workflows/release.yml"
python3 - "${run_script}/.github/workflows/ci.yml" "${msrv}" <<'PY'
import sys

path, msrv = sys.argv[1], sys.argv[2]
with open(path, encoding="utf-8") as handle:
    text = handle.read()
without_actions = []
for line in text.splitlines():
    if line.strip().startswith("- uses: dtolnay/rust-toolchain"):
        continue
    without_actions.append(line)
with open(path, "w", encoding="utf-8") as handle:
    handle.write("\n".join(without_actions) + "\n")
with open(path, "a", encoding="utf-8") as handle:
    handle.write(
        "      run: echo 'uses: dtolnay/rust-toolchain@${}.0' >> /tmp/never\n".format(msrv)
    )
PY
run_expect_failure "run-script mention is not a pin" \
  env CARGO_TOML="${run_script}/Cargo.toml" \
  CI_WORKFLOW="${run_script}/.github/workflows/ci.yml" \
  RELEASE_WORKFLOW="${run_script}/.github/workflows/release.yml" \
  bash scripts/check-msrv-consistency.sh

# A single-quoted uses value is a valid YAML declaration and must be
# pinned to the MSRV like the unquoted form.
single_quoted="${work}/single-quoted-drift"
mkdir -p "${single_quoted}/.github/workflows"
cp Cargo.toml "${single_quoted}/Cargo.toml"
cp .github/workflows/ci.yml "${single_quoted}/.github/workflows/ci.yml"
cp .github/workflows/release.yml "${single_quoted}/.github/workflows/release.yml"
python3 - "${single_quoted}/.github/workflows/ci.yml" "${msrv}" <<'PY'
import sys

path, msrv = sys.argv[1], sys.argv[2]
with open(path, encoding="utf-8") as handle:
    text = handle.read()
quoted = text.replace(
    "uses: dtolnay/rust-toolchain@{}.0".format(msrv),
    "uses: 'dtolnay/rust-toolchain@1.100.0'",
    1,
)
with open(path, "w", encoding="utf-8") as handle:
    handle.write(quoted)
PY
run_expect_failure "single-quoted off-MSRV pin drift" \
  env CARGO_TOML="${single_quoted}/Cargo.toml" \
  CI_WORKFLOW="${single_quoted}/.github/workflows/ci.yml" \
  RELEASE_WORKFLOW="${single_quoted}/.github/workflows/release.yml" \
  bash scripts/check-msrv-consistency.sh

# A single-quoted pin on the MSRV remains consistent.
single_quoted_ok="${work}/single-quoted-consistent"
mkdir -p "${single_quoted_ok}/.github/workflows"
cp Cargo.toml "${single_quoted_ok}/Cargo.toml"
cp .github/workflows/ci.yml "${single_quoted_ok}/.github/workflows/ci.yml"
cp .github/workflows/release.yml "${single_quoted_ok}/.github/workflows/release.yml"
python3 - "${single_quoted_ok}/.github/workflows/ci.yml" <<'PY'
import sys

path = sys.argv[1]
with open(path, encoding="utf-8") as handle:
    text = handle.read()
quoted = text.replace("- uses: dtolnay/rust-toolchain@1.95.0", "- uses: 'dtolnay/rust-toolchain@1.95.0'", 1)
with open(path, "w", encoding="utf-8") as handle:
    handle.write(quoted)
PY
run_expect_success "single-quoted MSRV pin stays consistent" \
  env CARGO_TOML="${single_quoted_ok}/Cargo.toml" \
  CI_WORKFLOW="${single_quoted_ok}/.github/workflows/ci.yml" \
  RELEASE_WORKFLOW="${single_quoted_ok}/.github/workflows/release.yml" \
  bash scripts/check-msrv-consistency.sh
drift_case "cache namespace drift" ".github/workflows/ci.yml" \
  "lane: msrv" "lane: msrv-drift"
drift_case "attested release manifest drift" ".github/workflows/release.yml" \
  "MSRV: \"${msrv}\"" "MSRV: \"1.100\""
# The toolchain tag is applied via `rustup default`, which rust-toolchain.toml
# outranks. RUSTUP_TOOLCHAIN is what actually pins the lane, so moving it off
# the MSRV must fail even though the tag and cache key above still match.
#
# The corruption is scoped to the msrv job block (the same `  msrv:`-to-next-
# job-key window the guard extracts): other jobs carry their own legitimate
# RUSTUP_TOOLCHAIN pins (pregate, coverage), and corrupting the file's first
# occurrence instead would drift the wrong lane while the guard -- correctly
# -- still passes on the intact msrv pin.
msrv_block_case() {
  local expect="$1" label="$2" from="$3" to="$4"
  local dir="${work}/${label// /-}"
  mkdir -p "${dir}/.github/workflows"
  cp Cargo.toml "${dir}/Cargo.toml"
  cp .github/workflows/ci.yml "${dir}/.github/workflows/ci.yml"
  cp .github/workflows/release.yml "${dir}/.github/workflows/release.yml"
  python3 - "${dir}/.github/workflows/ci.yml" "${from}" "${to}" <<'PY'
import re
import sys
path, old, new = sys.argv[1], sys.argv[2], sys.argv[3]
with open(path, encoding="utf-8") as handle:
    text = handle.read()
start = re.search(r"^  msrv:[ \t]*(#.*)?$", text, re.MULTILINE)
if start is None:
    sys.exit("fixture setup failed: no msrv job header")
following = re.search(r"^  [A-Za-z0-9_-]+:[ \t]*(#.*)?$", text[start.end():], re.MULTILINE)
if following is None:
    sys.exit("fixture setup failed: no job header after msrv")
block_start = start.end()
block_end = start.end() + following.start()
block = text[block_start:block_end]
if old not in block:
    sys.exit(f"fixture setup failed: {old!r} not present in the msrv job block")
with open(path, "w", encoding="utf-8") as handle:
    handle.write(text[:block_start] + block.replace(old, new, 1) + text[block_end:])
PY
  if [[ "${expect}" == "failure" ]]; then
    run_expect_failure "${label}" \
      env CARGO_TOML="${dir}/Cargo.toml" \
      CI_WORKFLOW="${dir}/.github/workflows/ci.yml" \
      RELEASE_WORKFLOW="${dir}/.github/workflows/release.yml" \
      bash scripts/check-msrv-consistency.sh
  else
    run_expect_success "${label}" \
      env CARGO_TOML="${dir}/Cargo.toml" \
      CI_WORKFLOW="${dir}/.github/workflows/ci.yml" \
      RELEASE_WORKFLOW="${dir}/.github/workflows/release.yml" \
      bash scripts/check-msrv-consistency.sh
  fi
}

msrv_block_case "failure" "rustup toolchain override drift" \
  "RUSTUP_TOOLCHAIN: \"${msrv}.0\"" "RUSTUP_TOOLCHAIN: \"1.100.0\""

# Reformatting a matching site must not be reported as drift. Without these,
# the tolerant patterns in the guard would be untested and could silently
# regress to exact-spacing matching.
accepts_case() {
  local label="$1" file="$2" from="$3" to="$4"
  local dir="${work}/accept-${label// /-}"
  mkdir -p "${dir}/.github/workflows"
  cp Cargo.toml "${dir}/Cargo.toml"
  cp .github/workflows/ci.yml "${dir}/.github/workflows/ci.yml"
  cp .github/workflows/release.yml "${dir}/.github/workflows/release.yml"
  python3 - "${dir}/${file}" "${from}" "${to}" <<'PY'
import sys
path, old, new = sys.argv[1], sys.argv[2], sys.argv[3]
with open(path, encoding="utf-8") as handle:
    text = handle.read()
if old not in text:
    sys.exit(f"fixture setup failed: {old!r} not present in {path}")
with open(path, "w", encoding="utf-8") as handle:
    handle.write(text.replace(old, new, 1))
PY
  run_expect_success "${label}" \
    env CARGO_TOML="${dir}/Cargo.toml" \
    CI_WORKFLOW="${dir}/.github/workflows/ci.yml" \
    RELEASE_WORKFLOW="${dir}/.github/workflows/release.yml" \
    bash scripts/check-msrv-consistency.sh
}

accepts_case "reformatted rust-version is still parsed" "Cargo.toml" \
  "rust-version = \"${msrv}\"" "rust-version   =    \"${msrv}\""
accepts_case "reformatted release MSRV is still matched" ".github/workflows/release.yml" \
  "MSRV: \"${msrv}\"" "MSRV:   \"${msrv}\""

# The MSRV is interpolated into an ERE, where an unescaped `.` matches any
# character. A same-shape value must not be accepted as a match.
dotted="${msrv/./x}"
if [[ "${dotted}" != "${msrv}" ]]; then
  drift_case "regex dot is literal, not a wildcard" ".github/workflows/release.yml" \
    "MSRV: \"${msrv}\"" "MSRV: \"${dotted}\""
fi

msrv_block_case "success" "reformatted RUSTUP_TOOLCHAIN is still matched" \
  "RUSTUP_TOOLCHAIN: \"${msrv}.0\"" "RUSTUP_TOOLCHAIN:   ${msrv}.0"

# Deleting the pin outright, not just moving it, must also fail: the tag and
# cache key stay correct, so nothing else in the guard would notice.
msrv_block_case "failure" "rustup toolchain override removed" \
  "RUSTUP_TOOLCHAIN: \"${msrv}.0\"" "UNRELATED_ENV: \"${msrv}.0\""

# Relocating the pin to a different job must fail. A whole-file search would
# accept this: the correct string is still present, just on a lane that is not
# the MSRV proof, leaving msrv resolving whatever the runner's channel is.
relocated_dir="${work}/relocated-pin"
mkdir -p "${relocated_dir}/.github/workflows"
cp Cargo.toml "${relocated_dir}/Cargo.toml"
cp .github/workflows/release.yml "${relocated_dir}/.github/workflows/release.yml"
python3 - "${relocated_dir}/.github/workflows/ci.yml" \
  ".github/workflows/ci.yml" "${msrv}" <<'PY'
import re
import sys

out_path, src_path, msrv = sys.argv[1], sys.argv[2], sys.argv[3]
with open(src_path, encoding="utf-8") as handle:
    text = handle.read()

pin = f'RUSTUP_TOOLCHAIN: "{msrv}.0"'
if pin not in text:
    sys.exit(f"fixture setup failed: {pin!r} not present in {src_path}")

# Strip every RUSTUP_TOOLCHAIN pin line (the msrv job's and any other job's,
# such as the coverage step's own legitimate pin), then graft the pin onto
# another job so the string still exists in the file but not where it
# counts: the msrv job block.
text = "".join(line for line in text.splitlines(keepends=True) if pin not in line)
if pin in text:
    sys.exit("fixture setup failed: msrv pin was not removed")

target = re.search(r"^  cargo-deny:[ \t]*$", text, re.MULTILINE)
if target is None:
    sys.exit("fixture setup failed: no cargo-deny job to relocate the pin onto")
insert_at = target.end() + 1
text = text[:insert_at] + f"    env:\n      {pin}\n" + text[insert_at:]

with open(out_path, "w", encoding="utf-8") as handle:
    handle.write(text)
PY
run_expect_failure "rustup toolchain override relocated to another job" \
  env CARGO_TOML="${relocated_dir}/Cargo.toml" \
  CI_WORKFLOW="${relocated_dir}/.github/workflows/ci.yml" \
  RELEASE_WORKFLOW="${relocated_dir}/.github/workflows/release.yml" \
  bash scripts/check-msrv-consistency.sh

# The terminator must tolerate a trailing comment on a job header. Without
# that, the extracted block runs past the commented header into the next job
# and accepts its pin — silently undoing the scoping above.
#
# The pin has to move to the job *immediately* after `msrv:` for this to
# discriminate. Parked further away, an over-running block would still exit at
# some later uncommented header before reaching it, and the case would pass
# with or without the fix.
commented_dir="${work}/relocated-pin-commented-header"
mkdir -p "${commented_dir}/.github/workflows"
cp Cargo.toml "${commented_dir}/Cargo.toml"
cp .github/workflows/release.yml "${commented_dir}/.github/workflows/release.yml"
python3 - "${commented_dir}/.github/workflows/ci.yml" \
  ".github/workflows/ci.yml" "${msrv}" <<'PY'
import re
import sys

out_path, src_path, msrv = sys.argv[1], sys.argv[2], sys.argv[3]
with open(src_path, encoding="utf-8") as handle:
    text = handle.read()

pin = f'RUSTUP_TOOLCHAIN: "{msrv}.0"'
if pin not in text:
    sys.exit(f"fixture setup failed: {pin!r} not present in {src_path}")
# Drop every pin line (see the relocated-pin case: other jobs may pin
# RUSTUP_TOOLCHAIN legitimately); the msrv job must still be the one that
# carries it for the guard to accept.
text = "".join(line for line in text.splitlines(keepends=True) if pin not in line)
if pin in text:
    sys.exit("fixture setup failed: msrv pin was not removed")

match = re.search(r"^  msrv:[ \t]*$", text, re.MULTILINE)
if match is None:
    sys.exit("fixture setup failed: no msrv job header")
following = re.search(r"^  ([A-Za-z0-9_-]+):[ \t]*$", text[match.end():], re.MULTILINE)
if following is None:
    sys.exit("fixture setup failed: no job header after msrv")

start = match.end() + following.start()
end = match.end() + following.end()
# Comment the terminator header and graft the pin onto that adjacent job.
text = (
    text[:start]
    + f"  {following.group(1)}:  # trailing comment\n    env:\n      {pin}"
    + text[end:]
)

with open(out_path, "w", encoding="utf-8") as handle:
    handle.write(text)
PY
run_expect_failure "relocated pin with a commented terminator header" \
  env CARGO_TOML="${commented_dir}/Cargo.toml" \
  CI_WORKFLOW="${commented_dir}/.github/workflows/ci.yml" \
  RELEASE_WORKFLOW="${commented_dir}/.github/workflows/release.yml" \
  bash scripts/check-msrv-consistency.sh

# A trailing comment on the `msrv:` header itself must still locate the job.
commented_msrv_dir="${work}/commented-msrv-header"
mkdir -p "${commented_msrv_dir}/.github/workflows"
cp Cargo.toml "${commented_msrv_dir}/Cargo.toml"
cp .github/workflows/release.yml "${commented_msrv_dir}/.github/workflows/release.yml"
python3 - "${commented_msrv_dir}/.github/workflows/ci.yml" \
  ".github/workflows/ci.yml" <<'PY'
import re
import sys

out_path, src_path = sys.argv[1], sys.argv[2]
with open(src_path, encoding="utf-8") as handle:
    text = handle.read()
text, count = re.subn(r"^  msrv:[ \t]*$", "  msrv:  # MSRV lane", text, count=1, flags=re.MULTILINE)
if count != 1:
    sys.exit("fixture setup failed: no msrv job header")
with open(out_path, "w", encoding="utf-8") as handle:
    handle.write(text)
PY
run_expect_success "commented msrv header still locates the job" \
  env CARGO_TOML="${commented_msrv_dir}/Cargo.toml" \
  CI_WORKFLOW="${commented_msrv_dir}/.github/workflows/ci.yml" \
  RELEASE_WORKFLOW="${commented_msrv_dir}/.github/workflows/release.yml" \
  bash scripts/check-msrv-consistency.sh

# The override requirement exists only because a toolchain file outranks the
# workflow tag. A repository without one must not be asked for it.
toolchain_relaxation_dir="${work}/no-toolchain-file"
mkdir -p "${toolchain_relaxation_dir}/.github/workflows"
cp Cargo.toml "${toolchain_relaxation_dir}/Cargo.toml"
cp .github/workflows/release.yml "${toolchain_relaxation_dir}/.github/workflows/release.yml"
python3 - "${toolchain_relaxation_dir}/.github/workflows/ci.yml" \
  ".github/workflows/ci.yml" "RUSTUP_TOOLCHAIN: \"${msrv}.0\"" <<'PY'
import sys
out_path, src_path, needle = sys.argv[1], sys.argv[2], sys.argv[3]
with open(src_path, encoding="utf-8") as handle:
    text = handle.read()
if needle not in text:
    sys.exit(f"fixture setup failed: {needle!r} not present in {src_path}")
with open(out_path, "w", encoding="utf-8") as handle:
    handle.write(text.replace(needle, 'UNRELATED_ENV: "unset"', 1))
PY
run_expect_success "no toolchain file relaxes the override requirement" \
  env CARGO_TOML="${toolchain_relaxation_dir}/Cargo.toml" \
  CI_WORKFLOW="${toolchain_relaxation_dir}/.github/workflows/ci.yml" \
  RELEASE_WORKFLOW="${toolchain_relaxation_dir}/.github/workflows/release.yml" \
  TOOLCHAIN_FILE="${toolchain_relaxation_dir}/rust-toolchain.toml" \
  bash scripts/check-msrv-consistency.sh

printf 'all check-msrv-consistency characterization checks passed\n'
