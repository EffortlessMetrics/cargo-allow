#!/usr/bin/env bash
# Characterization checks for scripts/proof-direct-floors.sh and
# scripts/proof-advisory-products.sh.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT}"

fail() {
  printf 'fail %s\n' "$1" >&2
  exit 1
}

ok() {
  printf 'ok %s\n' "$1"
}

contains() {
  local haystack="$1" needle="$2" label="$3"
  case "$haystack" in
    *"$needle"*) ok "$label" ;;
    *) fail "$label" ;;
  esac
}

PROOF="scripts/proof-direct-floors.sh"
COLLECTOR="scripts/proof-advisory-products.sh"

bash -n "$PROOF" || fail "proof script parses"
ok "proof script parses"
bash -n "$COLLECTOR" || fail "collector parses"
ok "collector parses"

registry="$(sed -n '/^product_roots() {/,/^}/p' "$PROOF")"
[[ -n "$registry" ]] || fail "registry function present"
contains "$registry" '"cargo-allow"' "registry maps cargo-allow"
contains "$registry" '"effortless-repo-protocol"' "registry maps shared root protocol"
contains "$registry" '"effortless-repo-snapshot"' "registry maps shared root snapshot"
contains "$registry" '"effortless-repo-edit"' "registry maps shared root edit"
contains "$registry" '"effortless-rust-source-index"' "registry maps shared root source-index"
contains "$registry" '"cargo-intent"' "registry maps cargo-intent"
contains "$registry" '"cargo-proof"' "registry maps cargo-proof"
contains "$registry" 'return 1' "unregistered products fail closed"

proof_text="$(cat "$PROOF")"
contains "$proof_text" \
  'floor_product_workspace.py' \
  "proof constructs the selected product workspace"
contains "$proof_text" \
  'product-workspace-identity.json' \
  "proof retains the workspace projection identity"
contains "$proof_text" \
  '--skip minimum_direct_version_drift' \
  "floored test class skips the drift meta-tests"
contains "$proof_text" \
  '--skip check_exits_zero_when_every_release_set_receipt_is_current' \
  "floored test class skips the release-set check meta-test"
contains "$proof_text" \
  '--skip minimum_direct_version_fixtures_retained_proof_receipt_is_law_clean' \
  "floored test class skips the retained-receipt law meta-test"
contains "$proof_text" "tr -d '\r'" "digests are line-ending independent"

collector_text="$(cat "$COLLECTOR")"
contains "$collector_text" 'export CI_PROOF_CLASSES="check"' "collector pins the check-only class"
contains "$collector_text" 'for product in shared cargo-intent cargo-proof; do' \
  "collector iterates exactly the advisory products"
contains "$collector_text" 'export CI_PROOF_PRODUCT="$product"' \
  "collector pins the product identity per product"
contains "$collector_text" 'rm -f -- "$CI_PROOF_OUT" "$selection_out"' \
  "collector clears prior retained outputs"
contains "$collector_text" '[[ ! -s "$CI_PROOF_OUT" ]]' \
  "collector requires a current advisory receipt"
contains "$collector_text" '[[ ! -s "$selection_out" ]]' \
  "collector requires a current selection companion"
contains "$collector_text" 'statuses+=("$product:$status")' \
  "collector retains each advisory product result"

# An unregistered product must fail closed before any worktree exists.
work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT
if CI_PROOF_PRODUCT="not-a-product" CI_PROOF_OUT="${work}/receipt.json" \
  bash "$PROOF" >"${work}/out.log" 2>&1; then
  fail "unregistered product fails closed"
fi
grep -q "unknown product 'not-a-product'" "${work}/out.log" ||
  fail "unregistered product error names the product"
ok "unregistered product fails closed"

# A producer that fails before emitting its current outputs must not inherit
# the retained receipt or selection companion from an earlier run. A producer
# that emits both typed artifacts may remain non-zero because advisory rows are
# report-only and carry their non-clean disposition in the receipt itself.
fixture="${work}/advisory-collector"
mkdir -p "${fixture}/scripts" "${fixture}/docs/ci/receipts"
cp "$COLLECTOR" "${fixture}/scripts/proof-advisory-products.sh"
cat >"${fixture}/scripts/proof-direct-floors.sh" <<'STUB'
#!/usr/bin/env bash
set -u
selection_out="${CI_PROOF_OUT%.json}.selection.md"
mode="${STUB_MODE:-partial}"
if [[ "$mode" == "typed" || "$CI_PROOF_PRODUCT" == "cargo-proof" ]]; then
  printf '{"product":"%s","result":"instrument_failure"}\n' "$CI_PROOF_PRODUCT" >"$CI_PROOF_OUT"
  printf '# current %s selection\n' "$CI_PROOF_PRODUCT" >"$selection_out"
  exit 7
fi
if [[ "$CI_PROOF_PRODUCT" == "cargo-intent" ]]; then
  printf '{"product":"cargo-intent","result":"instrument_failure"}\n' >"$CI_PROOF_OUT"
  exit 8
fi
exit 9
STUB
git -C "$fixture" init -q

for product in shared cargo-intent cargo-proof; do
  printf 'stale %s receipt\n' "$product" \
    >"${fixture}/docs/ci/receipts/direct-floor-proof-${product}-v1.json"
  printf 'stale %s selection\n' "$product" \
    >"${fixture}/docs/ci/receipts/direct-floor-proof-${product}-v1.selection.md"
done

if (
  cd "$fixture"
  bash scripts/proof-advisory-products.sh >"${work}/collector-partial.log" 2>&1
); then
  fail "stale advisory outputs cannot satisfy a failed producer"
fi
[[ ! -e "${fixture}/docs/ci/receipts/direct-floor-proof-shared-v1.json" ]] ||
  fail "failed shared producer cannot retain a stale receipt"
[[ ! -e "${fixture}/docs/ci/receipts/direct-floor-proof-shared-v1.selection.md" ]] ||
  fail "failed shared producer cannot retain a stale selection"
[[ -s "${fixture}/docs/ci/receipts/direct-floor-proof-cargo-intent-v1.json" ]] ||
  fail "cargo-intent current receipt remains visible"
[[ ! -e "${fixture}/docs/ci/receipts/direct-floor-proof-cargo-intent-v1.selection.md" ]] ||
  fail "missing cargo-intent selection cannot inherit a stale companion"
[[ -s "${fixture}/docs/ci/receipts/direct-floor-proof-cargo-proof-v1.json" ]] ||
  fail "typed cargo-proof receipt is retained"
[[ -s "${fixture}/docs/ci/receipts/direct-floor-proof-cargo-proof-v1.selection.md" ]] ||
  fail "typed cargo-proof selection is retained"
grep -q 'shared emitted no current typed receipt' "${work}/collector-partial.log" ||
  fail "missing current receipt is diagnosed"
grep -q 'cargo-intent emitted no current selection companion' "${work}/collector-partial.log" ||
  fail "missing current selection is diagnosed"
grep -q 'shared:9 cargo-intent:8 cargo-proof:7' "${work}/collector-partial.log" ||
  fail "all advisory statuses remain visible"
ok "stale advisory outputs cannot satisfy a failed producer"

if ! (
  cd "$fixture"
  STUB_MODE=typed bash scripts/proof-advisory-products.sh >"${work}/collector-typed.log" 2>&1
); then
  cat "${work}/collector-typed.log" >&2
  fail "typed non-clean advisory receipts remain report-only"
fi
for product in shared cargo-intent cargo-proof; do
  [[ -s "${fixture}/docs/ci/receipts/direct-floor-proof-${product}-v1.json" ]] ||
    fail "typed $product receipt is retained"
  [[ -s "${fixture}/docs/ci/receipts/direct-floor-proof-${product}-v1.selection.md" ]] ||
    fail "typed $product selection is retained"
done
grep -q 'shared:7 cargo-intent:7 cargo-proof:7' "${work}/collector-typed.log" ||
  fail "typed non-clean statuses remain visible"
ok "typed non-clean advisory receipts remain report-only"

# Run the dispatch step itself, with the checkout's old receipts in place.
# The workflow uses Bash on Ubuntu. No GitHub access or proof build is needed.
workflow=".github/workflows/floor-receipt-regeneration.yml"
dispatch="$work/runner checkout"
mkdir -p "$dispatch/scripts" "$dispatch/docs/ci/receipts" "$dispatch/runner temp"
awk '
  /^        id: regenerate$/ { step = 1 }
  /^      - / { step = body = 0 }
  step && /^        run: \|$/ { body = 1; next }
  body { sub(/^          /, ""); print }
' "$workflow" >"$dispatch/run.sh"
[[ -s "$dispatch/run.sh" ]] || fail "regeneration step is missing"
bash -n "$dispatch/run.sh" || fail "regeneration step parses"
upload="$(sed -n '/^      - name: Upload fresh receipts/,$p' "$workflow")"
contains "$upload" "if: \${{ !cancelled() && steps.regenerate.outputs.files != '' }}" "upload requires fresh output"
contains "$upload" 'name: ${{ steps.regenerate.outputs.name }}' "upload uses the proof outcome"
contains "$upload" 'path: ${{ steps.regenerate.outputs.files }}' "upload uses the selected files"
contains "$upload" "if-no-files-found: error" "missing files fail the upload"
contains "$(cat "$workflow")" 'CHECKED_REF: ${{ steps.source.outputs.ref }}' "dispatch checks the selected ref"
contains "$(cat "$workflow")" 'SOURCE_COMMIT: ${{ steps.source.outputs.commit }}' "dispatch uses the checked out commit"

for product in cargo-allow shared cargo-intent cargo-proof; do
  base="$dispatch/docs/ci/receipts/direct-floor-proof-$product-v1"
  printf 'old\n' >"$base.json"
  printf 'old\n' >"$base.selection.md"
done
cat >"$dispatch/scripts/proof-direct-floors.sh" <<'STUB'
set -eu
printf '%s:%s\n' "$CI_PROOF_PRODUCT" "$CI_PROOF_CLASSES" >>calls
[[ "$MODE" != early ]] || exit 9
printf 'new\n' >"$CI_PROOF_OUT"
companion="${CI_PROOF_OUT%.json}.selection.md"
if [[ "$MODE" == empty ]]; then
  : >"$companion"
elif [[ "$MODE" == symlink ]]; then
  ln -s "$CI_PROOF_OUT" "$companion"
elif [[ "$MODE" != missing ]]; then
  printf 'new\n' >"$companion"
fi
if [[ "$MODE" == failed && "$CI_PROOF_PRODUCT" == cargo-allow ]]; then exit 7; fi
STUB

commit=0123456789abcdef0123456789abcdef01234567
# mode, products, expected status, file count, optional request and checkout results
dispatch_fixture() (
  cd "$dispatch"
  export MODE="$1" PRODUCTS="$2"
  export SOURCE_REF="${5-fix/selected}" CHECKED_REF="${6-fix/selected}" SOURCE_COMMIT="${7-$commit}"
  export GITHUB_OUTPUT="$PWD/outputs" RUNNER_TEMP="$PWD/runner temp"
  local expected="$3" count="$4" status=0 file prefix
  : >calls
  : >outputs
  bash run.sh >step.log 2>&1 || status=$?
  if (( status != expected )); then
    cat step.log >&2
    fail "regeneration status $status for $MODE '$PRODUCTS', expected $expected"
  fi
  for file in docs/ci/receipts/*; do
    [[ "$(cat "$file")" == old ]] || fail "dispatch changed a retained receipt"
  done
  if (( count == 0 )); then
    [[ ! -s outputs ]] || fail "unexpected upload without current files"
    return
  fi
  prefix=regenerated-floor-receipts
  if (( status )); then prefix=floor-receipt-diagnostics; fi
  grep -Fxq "name=$prefix-$commit" outputs || fail "wrong artifact label for $MODE"
  awk '/^END_OF_FILES$/ { files=0 } files { print } /^files<<END_OF_FILES$/ { files=1 }' outputs >paths
  [[ "$(tail -n 1 outputs)" == END_OF_FILES ]] || fail "unterminated upload list"
  [[ "$(sort -u paths | wc -l)" -eq "$count" && "$(wc -l <paths)" -eq "$count" ]] ||
    fail "expected $count distinct current output files for $MODE"
  while IFS= read -r file; do
    [[ "$file" == "$RUNNER_TEMP/"* && -f "$file" && ! -L "$file" ]] || fail "unexpected path for $MODE"
    [[ "$(cat "$file")" == new ]] || fail "stale output for $MODE"
  done <paths
)

dispatch_fixture clean "" 0 8
[[ "$(cat "$dispatch/calls")" == $'cargo-allow:check,test,package\nshared:check\ncargo-intent:check\ncargo-proof:check' ]] ||
  fail "default regeneration classes"
dispatch_fixture clean "shared, cargo-proof" 0 4
[[ "$(cat "$dispatch/calls")" == $'shared:check\ncargo-proof:check' ]] || fail "subset selection"
for product in shared cargo-proof; do
  for suffix in json selection.md; do
    grep -Fq "/direct-floor-proof-$product-v1.$suffix" "$dispatch/paths" ||
      fail "subset omitted $product $suffix"
  done
done
dispatch_fixture clean cargo-allow 0 2 "$commit" ""
dispatch_fixture clean cargo-allow 0 2 0123456789ABCDEF0123456789ABCDEF01234567 ""
dispatch_fixture early cargo-allow 1 0
dispatch_fixture missing cargo-allow 1 1
dispatch_fixture empty cargo-allow 1 1
dispatch_fixture symlink cargo-allow 1 1
dispatch_fixture failed cargo-allow,shared 1 4
for invalid in "shared," ",shared" "shared,,cargo-proof" "shared, shared" "shared,unknown" $'shared\ncargo-proof'; do
  dispatch_fixture invalid "$invalid" 2 0
  [[ ! -s "$dispatch/calls" ]] || fail "invalid request started a proof"
done
reject_source() {
  dispatch_fixture clean cargo-allow 2 0 "$@"
  [[ ! -s "$dispatch/calls" ]] || fail "incorrect source started a proof"
}
reject_source "" refs/heads/main
reject_source " " refs/heads/main
reject_source "fix/selected "
reject_source $'\nfix/selected'
reject_source "$commit" "" ffffffffffffffffffffffffffffffffffffffff
reject_source fix/selected fix/selected ""
ok "dispatch binds the request to checkout and uses the checked out commit in archive names"
ok "dispatch isolates fresh selections, preserves diagnostics and rejects invalid requests"

bash scripts/test-proof-direct-floors-protocol.sh
