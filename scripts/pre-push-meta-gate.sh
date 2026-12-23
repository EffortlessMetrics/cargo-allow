#!/usr/bin/env bash
# Local subset of .github/workflows/ci.yml (#4338). No hook installation,
# fetching, receipt regeneration or publication. Test with test-pre-push-meta-gate.py.
set -euo pipefail

if (( $# )); then
  echo 'Usage: bash scripts/pre-push-meta-gate.sh' >&2
  exit 2
fi
cd "$(dirname "${BASH_SOURCE[0]}")/.."

# Work from this checkout, including when invoked from a subdirectory.
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_COMMON_DIR
unset GIT_OBJECT_DIRECTORY GIT_ALTERNATE_OBJECT_DIRECTORIES
unset GIT_CONFIG GIT_CONFIG_PARAMETERS GIT_CONFIG_COUNT GIT_IMPLICIT_WORK_TREE
unset GIT_GRAFT_FILE GIT_NO_REPLACE_OBJECTS GIT_REPLACE_REF_BASE GIT_PREFIX GIT_SHALLOW_FILE
unset CARGO_ALLOW_ROOT CARGO_ALLOW_CONFIG CARGO_ALLOW_MODE CARGO_ALLOW_QUIET SKIP_EVALUATE
export CARGO_NET_OFFLINE=true RUSTUP_AUTO_INSTALL=0 CARGO_TERM_COLOR=never
for tool in git cargo rustc python3; do
  if ! command -v "$tool" >/dev/null; then
    echo "pre-push: missing $tool on PATH. See CONTRIBUTING.md." >&2
    exit 1
  fi
done
if ! base="$(git rev-parse --verify --quiet 'refs/remotes/origin/main^{commit}')"; then
  echo 'pre-push: missing origin/main. Run git fetch origin main before retrying.' >&2
  exit 1
fi
if ! compiler="$(rustc --version)"; then
  echo 'pre-push: install the Rust toolchain, rustfmt and Clippy first. See CONTRIBUTING.md.' >&2
  exit 1
fi
printf 'Checking the working tree against origin/main (%s) with %s\n' "$base" "$compiler"
scratch="$(mktemp -d)"
trap 'rm -rf -- "$scratch"' EXIT
log="$scratch/step.log"

mirror() {
  local lane="$1" start=$SECONDS status
  shift
  printf 'mirror: ci.yml %s ... ' "$lane"
  if "$@" >"$log" 2>&1; then
    # A test filter with no matches also exits zero.
    if [[ "$1" == cargo && "$2" == test ]] &&
       ! grep -Eq '^test result: ok\. [1-9][0-9]* passed' "$log"; then
      echo 'no passing tests selected' >>"$log"
      status=1
    else
      printf 'ok (%ss)\n' "$((SECONDS - start))"
      return
    fi
  else
    status=$?
  fi
  printf 'FAILED (exit %s)\n' "$status"
  cat "$log" >&2
  printf 'Failed: %s\nReproduce: ' "$lane" >&2
  printf '%q ' "$@" >&2
  printf '\n' >&2
  case "$lane" in
    *freshness*) echo 'Review docs/ci/direct-floor-proof.md for the regeneration workflow. Never edit receipt digests.' >&2 ;;
    *baseline*) echo 'Review the derived package candidate against docs/dogfood/receipts/package-candidate-v2.example.json.' >&2 ;;
  esac
  exit "$status"
}

# pregate (ci.yml:129-172). Only run the separate syntax mirror with a
# supplied tool. Otherwise it would download actionlint.
if [[ -n "${ACTIONLINT_BIN:-}" ]]; then
  mirror 'pregate / Check workflow syntax' bash scripts/check-workflow-syntax.sh
else
  echo 'Workflow syntax stays in CI (set ACTIONLINT_BIN for an offline check).'
fi
mirror 'pregate / Merge-group checkout refs' python3 scripts/check-merge-group-checkout-refs.py
mirror 'pregate / Formatting' cargo fmt --all -- --check --config-path rustfmt.toml
mirror 'pregate / Source-exception no-new guard' \
  cargo run -p cargo-allow --locked -- check --mode no-new --format markdown
# The same check as CI with an explicit checkout and structured failure details.
mirror 'pregate / Retained direct-floor freshness' \
  cargo run -p cargo-allow --locked -- min-version-drift check --root . --format json

# package-smoke (ci.yml:738), Exact topology-selected package candidate artifact.
mirror 'package-smoke / Package candidate baseline' \
  python3 scripts/exact-candidate-package-candidate.py --mode baseline \
    --baseline docs/dogfood/receipts/package-candidate-v2.example.json

# Focus the test job's --tests and --bins proofs (ci.yml:1310) on local contracts.
mirror 'test / Contract cargo-allow package proof (source_tree_invariant)' \
  cargo test -p cargo-allow --locked --test source_tree_invariant
mirror 'test / Fast cargo-allow package proof (workflow_construction)' \
  cargo test -p cargo-allow --bins --locked workflow_construction
mirror 'test / Fast cargo-allow package proof (release_identity_denominator)' \
  cargo test -p cargo-allow --bins --locked release_identity_denominator_tests
# proof-route (ci.yml:1815). Keep the test plans in the gate's temp directory.
TMPDIR="$scratch" mirror 'proof-route / Routing controls' python3 scripts/test-ci-proof-route.py
# Full release-set clippy and Changie sensor commands (ci.yml:1212,1234).
mirror 'test / cargo-allow release-set clippy' \
  cargo clippy --locked --all-targets \
    -p cargo-allow -p allow-core -p allow-policy -p allow-policy-legacy -p allow-inventory -p allow-files -p allow-rust -p allow-match -p allow-report -p allow-diff -p effortless-repo-protocol -p effortless-repo-snapshot -p effortless-repo-edit \
    -- -D warnings
mirror 'test / Changie sensor self-dogfood' \
  cargo run -p cargo-allow --locked -- changie lint --format json
# Local counterpart to Verify exact merge-group policy-change evidence (ci.yml:1338).
# compare the pinned origin/main commit to the current working tree.
mirror 'test / Policy-change evidence' \
  cargo run -p cargo-allow --locked -- diff --base "$base" --format markdown --require-change-note

echo 'Local checks passed. Hosted CI still qualifies the merge group.'
