#!/usr/bin/env bash
# Full-adapter characterization for #4165 and #4164. Cargo, git, and gh are stubs;
# jq is real. No compilation, network, or live check publication occurs.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
mkdir -p "${ROOT}/target"
work="$(mktemp -d "${ROOT}/target/review-readiness-fixture.XXXXXX")"
trap 'rm -rf "${work}"' EXIT
mkdir -p "${work}/bin" "${work}/repo/.allow/review-dispositions" "${work}/tmp"
export REAL_JQ REAL_MKTEMP
REAL_JQ="$(command -v jq)"
REAL_MKTEMP="$(command -v mktemp)"

# Native jq on Git Bash otherwise emits CRLF into shell variables.
cat >"${work}/bin/jq" <<'SH'
#!/usr/bin/env bash
if [ "$1" = "-n" ] && [ -n "${FIXTURE_STATE:-}" ]; then
  printf '%s\n' "$@" >>"${FIXTURE_STATE}/jq-args-live"
fi
case "${FIXTURE_JQ_FAILURE:-none}:$1:${2:-}" in
  validate:-se:* | conclusion:-er:.conclusion | summary:-er:.conclusion_reasons* | snapshot:-cse:* | live:-n:* | candidate:-r:--arg | selected:-r:.head_sha*)
    printf 'private-jq-canary\n' >&2
    exit 27
    ;;
esac
if [[ "${OSTYPE}" == msys* ]]; then
  exec "${REAL_JQ}" -b "$@"
fi
exec "${REAL_JQ}" "$@"
SH

cat >"${work}/bin/mktemp" <<'SH'
#!/usr/bin/env bash
set -euo pipefail
count=0
if [ -f "${FIXTURE_STATE}/mktemp-count" ]; then
  read -r count <"${FIXTURE_STATE}/mktemp-count"
fi
count=$((count + 1))
printf '%s\n' "${count}" >"${FIXTURE_STATE}/mktemp-count"
if [ "${FIXTURE_MKTEMP_FAILURE}" -eq "${count}" ]; then
  printf 'private-mktemp-canary\n' >&2
  exit 31
fi
exec "${REAL_MKTEMP}" "$@"
SH

cat >"${work}/bin/git" <<'SH'
#!/usr/bin/env bash
set -euo pipefail
read -r pr <"${FIXTURE_STATE}/active-pr"
printf '%s\n' "$@" >>"${FIXTURE_STATE}/git-args-${pr}"
base="${FIXTURE_BASE_ID}" head=2
if [ "$pr" = 4166 ]; then base=6; head=5; fi
# The pinned v2 digest recipe passes -c <key>=<value> pairs before the
# subcommand; strip them so subcommand dispatch and positional checks
# keep their historical shape.
rest=("$@")
while [ "${rest[0]:-}" = "-c" ]; do rest=("${rest[@]:2}"); done
case "${rest[0]}" in
  fetch)
    [ "$*" = "fetch --no-tags --no-write-fetch-head --refmap= origin $(printf '%040d' "$base") $(printf '%040d' "$head")" ] || exit 93
    if [ "$pr" = "${FIXTURE_FETCH_FAIL_PR}" ]; then exit 29; fi
    exit "${FIXTURE_FETCH_STATUS}"
    ;;
  rev-parse)
    if [ "$3" = '--quiet' ]; then
      # Disposition binding probe: 0 present, 1 absent, other = probe fault.
      # The discovery probe and the delta-read probe can differ; the second
      # and later probes use FIXTURE_OBJECT_PROBE_STATUS_2 when set.
      count=0
      if [ -f "${FIXTURE_STATE}/probe-count" ]; then
        read -r count <"${FIXTURE_STATE}/probe-count"
      fi
      count=$((count + 1))
      printf '%s\n' "${count}" >"${FIXTURE_STATE}/probe-count"
      status="${FIXTURE_OBJECT_PROBE_STATUS}"
      if [ "${count}" -ge 2 ] && [ -n "${FIXTURE_OBJECT_PROBE_STATUS_2:-}" ]; then
        status="${FIXTURE_OBJECT_PROBE_STATUS_2}"
      fi
      case "${status}" in
        0) exit 0 ;;
        1) exit 1 ;;
        *) exit "${status}" ;;
      esac
    fi
    if [ "$3" = 'HEAD^{commit}' ]; then
      printf '%040d\n' "${FIXTURE_CHECKOUT_ID}"
      exit "${FIXTURE_CHECKOUT_STATUS}"
    fi
    case "$3" in
      *'^{tree}')
        printf '%040d\n' "${FIXTURE_SUBJECT_TREE}"
        exit "${FIXTURE_SUBJECT_TREE_STATUS}"
        ;;
    esac
    if [ "${FIXTURE_OBJECT_MODE}" = missing ]; then exit 128; fi
    if [ "${FIXTURE_OBJECT_MODE}" = wrong ]; then printf '%040d\n' 9
    else printf '%s\n' "${3%\^\{commit\}}"; fi
    exit "${FIXTURE_OBJECT_STATUS}"
    ;;
  ls-tree)
    # The push checkout is the base, not the source of a PR's review.
    [ "$*" = "ls-tree -z -l --full-tree $(printf '%040d' "$head") -- .allow/review-dispositions/" ] || exit 95
    printf 'private-tree-canary\n' >&2
    file="${FIXTURE_STATE}/head-${pr}.json"
    if [ -f "$file" ]; then
      mode=100644
      size="$(wc -c <"$file")"
      case "${FIXTURE_PUSH_INPUT:-}" in
        link) mode=120000 ;;
        oversized) size=8388609 ;;
        aggregate_bytes|at_byte_limit) size=8388608 ;;
        short_blob) size=$((size + 1)) ;;
      esac
      printf '%s blob %040d %s\t.allow/review-dispositions/pr %s.json\0' "$mode" "$head" "$size" "$pr"
      # Each name references the same blob. Every copy consumes space.
      case "${FIXTURE_PUSH_INPUT:-}" in
        duplicate) extra=1 ;;
        three) extra=2 ;;
        aggregate_bytes) extra=4 ;;
        at_byte_limit) extra=3 ;;
        aggregate_count) extra=4096 ;;
        oversized_tree) extra=0; head -c 4194304 /dev/zero ;;
        *) extra=0 ;;
      esac
      for ((i=0; i<extra; i++)); do
        printf '%s blob %040d %s\t.allow/review-dispositions/copy-%d.json\0' "$mode" "$head" "$size" "$i"
      done
    fi
    if [ "${FIXTURE_PUSH_INPUT:-}" = truncated_tree ]; then printf 'partial row'; fi
    if [ "${FIXTURE_PUSH_INPUT:-}" = partial_tree ]; then exit 29; fi
    ;;
  cat-file)
    [ "$*" = "cat-file blob $(printf '%040d' "$head")" ] || exit 96
    printf 'private-blob-canary\n' >&2
    cat "${FIXTURE_STATE}/head-${pr}.json"
    if [ "${FIXTURE_PUSH_INPUT:-}" = partial_blob ]; then exit 27; fi
    ;;
  merge-tree)
    printf '%s\n' "$*" >"${FIXTURE_STATE}/merge-tree-args"
    printf '%040d\n' "${FIXTURE_MERGE_TREE}"
    exit "${FIXTURE_MERGE_TREE_STATUS}"
    ;;
  rev-list)
    case "${FIXTURE_PARENT_MODE}" in
      base) base=9 ;; head) head=9 ;;
    esac
    if [ "${FIXTURE_PARENT_MODE}" = batch ]; then
      printf '%040d %040d\n' 7 8
      exit "${FIXTURE_PARENT_STATUS}"
    fi
    if [ "${FIXTURE_PARENT_MODE}" = foreign ]; then
      printf '%040d %040d\n' 7 8
      exit "${FIXTURE_PARENT_STATUS}"
    fi
    printf '%040d %040d' 7 "$base"
    if [ "${FIXTURE_PARENT_MODE}" != one ]; then printf ' %040d' "$head"; fi
    if [ "${FIXTURE_PARENT_MODE}" = three ]; then printf ' %040d' 9; fi
    printf '\n'
    exit "${FIXTURE_PARENT_STATUS}"
    ;;
  merge-base)
    if [ "$2" = --is-ancestor ]; then
      exit "${FIXTURE_ANCESTRY_STATUS}"
    fi
    printf '%s\n' "$@" >"${FIXTURE_STATE}/merge-base-args-${pr}"
    if [ "${FIXTURE_MERGE_BASE_OUTPUT}" != empty ]; then printf '%040d\n' 1; fi
    if [ "${FIXTURE_MERGE_BASE_OUTPUT}" = multiple ]; then printf '%040d\n' 3; fi
    exit "${FIXTURE_MERGE_BASE_STATUS}"
    ;;
  diff)
    printf 'private-git-canary\n' >&2
    if [ "$2" = --name-only ]; then
      # Even a failed command can emit a plausible partial bootstrap
      # list. The adapter must check its status before consuming it.
      if [ "${FIXTURE_DELTA_MODE:-}" = rename ]; then
        # A rename decomposed by --no-renames: the destination record plus
        # the source path it was renamed from. The source path is outside
        # the one-record rule, so the projection must see it and reject.
        printf '.allow/review-dispositions/fixture.json\nsrc.rs\n'
      else
        printf '.allow/review-dispositions/fixture.json\n'
      fi
      exit "${FIXTURE_DELTA_STATUS}"
    fi
    exit "${FIXTURE_DIFF_STATUS}"
    ;;
  *) exit 90 ;;
esac
SH

cat >"${work}/bin/cargo" <<'SH'
#!/usr/bin/env bash
set -euo pipefail
touch "${FIXTURE_STATE}/projector-called"
printf '%s\n' "$@" >"${FIXTURE_STATE}/projector-args"
live="" event=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    --live) live="$2"; shift ;;
    --event) event="$2"; shift ;;
  esac
  shift
done
read -r pr <"${FIXTURE_STATE}/active-pr"
cp "${live}" "${FIXTURE_STATE}/live-${pr}.json"
touch "${FIXTURE_STATE}/after-projector"
printf 'private-projector-canary\n' >&2
case "${FIXTURE_OUTPUT}" in
  empty) exit "${FIXTURE_CARGO_STATUS}" ;;
  invalid) printf '{private-invalid-json-canary\n'; exit "${FIXTURE_CARGO_STATUS}" ;;
esac
jq -n --slurpfile live "${live}" --arg event "${event}" --arg conclusion "${FIXTURE_CONCLUSION}" '
  {schema_id: "cargo-allow.review-readiness-check.v1", schema_version: 1,
   check_context: "review-readiness", repository: $live[0].repository,
   pr_number: $live[0].pr_number, event: $event, conclusion: $conclusion,
   conclusion_reasons: ["fixture typed result"],
   required_posture: (if $conclusion == "success" then "ready" else "draft" end),
   stale_green_invalidated: false, head_ledger_bootstrap: false,
   binding: ($live[0] | del(.review_protocol, .scope_claim_boundary) + {disposition_identity: ""}),
   claim_boundary: "mock transport fixture, no review performed"}' |
  jq "${FIXTURE_FILTER}"
if [ "${FIXTURE_OUTPUT}" = multiple ]; then
  printf '{}\n'
fi
exit "${FIXTURE_CARGO_STATUS}"
SH

cat >"${work}/bin/gh" <<'SH'
#!/usr/bin/env bash
set -euo pipefail
case "$1 $2" in
  'pr view')
    pr="$3"
    printf '%s\n' "$pr" >"${FIXTURE_STATE}/active-pr"
    printf '%s\n' "$@" >>"${FIXTURE_STATE}/pr-args-${pr}"
    ref=main head=2
    if [ "$pr" = 4166 ]; then ref=release/next; head=5; fi
    filter="${FIXTURE_PR_FILTER}" status="${FIXTURE_PR_STATUS}"
    if [ -e "${FIXTURE_STATE}/after-${FIXTURE_MOVE_AT}" ]; then
      status="${FIXTURE_READBACK_STATUS}"
      case "${FIXTURE_MOVE}" in
        base_ref) filter='.baseRefName = "other"' ;;
        head_ref) filter='.headRefName = "other"' ;;
        head) filter='.headRefOid = "0000000000000000000000000000000000000003"' ;;
        draft) filter='.isDraft = true' ;;
        closed) filter='.state = "CLOSED"' ;;
      esac
    fi
    printf 'private-snapshot-canary\n' >&2
    printf '{"baseRefName":"%s","baseRefOid":"%040d","headRefName":"fixture","headRefOid":"%040d","isDraft":false,"state":"OPEN"}\n' "$ref" 1 "$head" | jq "$filter"
    exit "$status"
    ;;
  'pr list')
    printf 'private-enumeration-canary\n' >&2
    printf '4165\n'
    if [ "${FIXTURE_TWO_PRS}" = 1 ]; then printf '4166\n'; fi
    exit "${FIXTURE_ENUMERATION_STATUS}"
    ;;
  api\ *)
    if [[ "$2" == */git/ref/heads/* ]]; then
      printf '%s\n' "$2" >>"${FIXTURE_STATE}/ref-reads"
      ref=main base="${FIXTURE_BASE_ID}" status="${FIXTURE_REF_STATUS}"
      case "$2" in
        "repos/EffortlessMetrics/cargo-allow/git/ref/heads/main") ;;
        "repos/EffortlessMetrics/cargo-allow/git/ref/heads/release%2Fnext") ref=release/next; base=6 ;;
        *) exit 94 ;;
      esac
      if [ -e "${FIXTURE_STATE}/after-${FIXTURE_MOVE_AT}" ]; then
        status="${FIXTURE_REF_READBACK_STATUS}"
        if [ "${FIXTURE_MOVE}" = base ]; then base=9; fi
      fi
      printf 'private-ref-canary\n' >&2
      case "${FIXTURE_REF_OUTPUT}" in
        missing) printf 'private-ref-canary: HTTP 404\n' >&2; exit 1 ;;
        malformed) printf '{private-ref-json-canary\n'; exit 0 ;;
      esac
      printf '{"ref":"refs/heads/%s","object":{"type":"commit","sha":"%040d"}}\n' "$ref" "$base" | jq "${FIXTURE_REF_FILTER}"
      exit "$status"
    fi
    printf '%s\n' "$2" >>"${FIXTURE_STATE}/api-calls"
    if [[ "$2" == */commits/* ]]; then
      touch "${FIXTURE_STATE}/after-lookup"
      if [ "${FIXTURE_LOOKUP_STATUS}" -ne 0 ]; then
        printf 'private-lookup-canary\n' >&2
        exit "${FIXTURE_LOOKUP_STATUS}"
      fi
      shift 2
      [ "$1" = --jq ] || exit 91
      # Apply the actual adapter query, so a broken name filter cannot
      # pass the update fixture by receiving an unconditional fake id.
      jq -r "$2" "${FIXTURE_STATE}/check-runs.json"
    else
      printf '%s\n' "$@" >"${FIXTURE_STATE}/mutation-args"
      if [ -f "${FIXTURE_STATE}/active-pr" ]; then
        read -r pr <"${FIXTURE_STATE}/active-pr"
      else
        pr=none
      fi
      printf '%s\n' "$@" >"${FIXTURE_STATE}/mutation-${pr}.args"
      printf 'private-publication-canary\n' >&2
      exit "${FIXTURE_WRITE_STATUS}"
    fi
    ;;
  *) exit 92 ;;
esac
SH
chmod +x "${work}/bin/"*
export PATH="${work}/bin:${PATH}" TMPDIR="${work}/tmp"
export GH_TOKEN=fixture-token GITHUB_REPOSITORY=EffortlessMetrics/cargo-allow
export PR_NUMBER=4165 PR_EVENT_ACTION=synchronize PR_HEAD_SHA GITHUB_SHA
GITHUB_SHA="$(printf '%040d' 7)"
PR_HEAD_SHA="$(printf '%040d' 2)"
unset CHECK_NAME

fail() {
  printf 'FAIL %s: %s\n' "${case_name}" "$1" >&2
  # This is entirely mocked output, bounded for diagnosing fixture
  # failures; no real credentials or API responses enter this suite.
  head -c 2000 "${FIXTURE_STATE}/log" >&2
  exit 1
}

run_case() {
  local case_name="$1" expected_status="$2" expected_write="$3" expected_message="$4"
  local result=0
  export FIXTURE_STATE="${work}/${case_name}"
  mkdir -p "${FIXTURE_STATE}"
  printf '%s\n' "${check_runs}" >"${FIXTURE_STATE}/check-runs.json"
  rm -f "${work}/repo/.allow/review-dispositions/second.json"
  if [ "${FIXTURE_LEDGER}" = ancestor ]; then
    printf '{"repository":"EffortlessMetrics/cargo-allow","pr_number":4165,"head_sha":"%040d"}\n' 3 \
      >"${work}/repo/.allow/review-dispositions/fixture.json"
  elif [ "${FIXTURE_LEDGER}" = exact ]; then
    printf '{"repository":"EffortlessMetrics/cargo-allow","pr_number":4165,"head_sha":"%040d"}\n' 2 \
      >"${work}/repo/.allow/review-dispositions/fixture.json"
    if [ "${FIXTURE_TWO_PRS}" = 1 ]; then
      printf '{"repository":"EffortlessMetrics/cargo-allow","pr_number":4166,"head_sha":"%040d"}\n' 5 \
        >"${work}/repo/.allow/review-dispositions/second.json"
    fi
  elif [ "${FIXTURE_LEDGER}" = wrong_subject ]; then
    printf '{"repository":"EffortlessMetrics/other","pr_number":4165,"head_sha":"%040d"}\n' 2 \
      >"${work}/repo/.allow/review-dispositions/fixture.json"
  elif [ "${FIXTURE_LEDGER}" = symbolic ]; then
    printf '{"repository":"EffortlessMetrics/cargo-allow","pr_number":4165,"head_sha":"HEAD"}\n' \
      >"${work}/repo/.allow/review-dispositions/fixture.json"
  elif [ "${FIXTURE_LEDGER}" = multi_document ]; then
    printf '{"repository":"EffortlessMetrics/cargo-allow","pr_number":4165,"head_sha":"%040d"}\n{}\n' 2 \
      >"${work}/repo/.allow/review-dispositions/fixture.json"
  elif [ "${FIXTURE_LEDGER}" = malformed ]; then
    printf '{' >"${work}/repo/.allow/review-dispositions/fixture.json"
  elif [ "${FIXTURE_LEDGER}" = ambiguous ]; then
    for file in fixture second; do
      printf '{"repository":"EffortlessMetrics/cargo-allow","pr_number":4165,"head_sha":"%040d"}\n' 2 \
        >"${work}/repo/.allow/review-dispositions/${file}.json"
    done
  elif [ "${FIXTURE_LEDGER}" = non_object ]; then
    printf '%s\n' "${FIXTURE_DOCUMENT}" >"${work}/repo/.allow/review-dispositions/fixture.json"
  elif [ "${FIXTURE_LEDGER}" = stale_and_exact ]; then
    printf '{"repository":"EffortlessMetrics/cargo-allow","pr_number":4165,"head_sha":"%040d"}\n' 2 \
      >"${work}/repo/.allow/review-dispositions/fixture.json"
    printf '{"repository":"EffortlessMetrics/cargo-allow","pr_number":4165,"head_sha":"%040d"}\n' 9 \
      >"${work}/repo/.allow/review-dispositions/second.json"
  else
    rm -f "${work}/repo/.allow/review-dispositions/fixture.json"
  fi
  if [ "$GITHUB_EVENT_NAME" = push ]; then
    local ledger="${work}/repo/.allow/review-dispositions"
    if [ -f "$ledger/fixture.json" ]; then
      cp "$ledger/fixture.json" "${FIXTURE_STATE}/head-4165.json"
    fi
    if [ -f "$ledger/second.json" ]; then
      cp "$ledger/second.json" "${FIXTURE_STATE}/head-4166.json"
    fi
    case "${FIXTURE_PUSH_INPUT:-}" in
      base_only) rm -f "${FIXTURE_STATE}/head-4165.json" ;;
      head_only) rm -f "$ledger/fixture.json" ;;
      conflicting_base) printf '{' >"$ledger/fixture.json" ;;
    esac
  fi
  (
    cd "${work}/repo"
    bash "${ROOT}/scripts/project-review-readiness.sh"
  ) >"${FIXTURE_STATE}/log" 2>&1 || result=$?
  [ "${result}" -eq "${expected_status}" ] || fail "exit ${result}, expected ${expected_status}"
  grep -Fq "${expected_message}" "${FIXTURE_STATE}/log" || fail "missing expected diagnostic"
  if grep -Eq 'private-.*-canary' "${FIXTURE_STATE}/log"; then
    fail "raw tool payload leaked"
  fi
  if [ "${expected_write}" = none ]; then
    [ ! -e "${FIXTURE_STATE}/mutation-args" ] || fail "unexpected API mutation"
  else
    grep -Fxq "${expected_write}" "${FIXTURE_STATE}/mutation-args" || fail "wrong API method"
    grep -Fxq "conclusion=${EXPECTED_CONCLUSION:-${FIXTURE_CONCLUSION}}" "${FIXTURE_STATE}/mutation-args" || fail "wrong conclusion"
    grep -Fq 'output[summary]=pair: base=' "${FIXTURE_STATE}/mutation-args" || fail "missing bound summary"
    if [ -e "${FIXTURE_STATE}/projector-called" ]; then
      grep -Fq 'fixture typed result' "${FIXTURE_STATE}/mutation-args" || fail "missing reason"
    else
      grep -Fq 'fails closed' "${FIXTURE_STATE}/mutation-args" || fail "missing discovery failure reason"
    fi
    if [ "${expected_write}" = PATCH ]; then
      grep -Fxq 'repos/EffortlessMetrics/cargo-allow/check-runs/42' "${FIXTURE_STATE}/mutation-args" || fail "wrong update id"
    else
      grep -Fxq 'name=review-readiness' "${FIXTURE_STATE}/mutation-args" || fail "wrong check identity"
    fi
  fi
  if [ "${expected_write}" = none ] || [ "${FIXTURE_WRITE_STATUS}" -ne 0 ]; then
    if grep -Eq 'review-readiness: (published|updated)' "${FIXTURE_STATE}/log"; then
      fail "failure printed a success message"
    fi
  fi
  if [[ "${expected_message}" == *'unusable projection'* ]]; then
    [ ! -e "${FIXTURE_STATE}/api-calls" ] || fail "invalid projection reached the API"
  fi
  if [[ "${case_name}" == input_* ]]; then
    [ ! -e "${FIXTURE_STATE}/projector-called" ] || fail "invalid input reached the projector"
    [ ! -e "${FIXTURE_STATE}/api-calls" ] || fail "invalid input reached the API"
  fi
  if [ "${case_name}" = historical_base ]; then
    jq -e --arg base "$(printf '%040d' 4)" --arg mb "$(printf '%040d' 1)" \
      '.base_sha == $base and .merge_base == $mb' "${FIXTURE_STATE}/live-4165.json" >/dev/null || fail "historical API base replaced the current exact ref"
    printf 'merge-base\n--all\n%040d\n%040d\n' 4 2 >"${FIXTURE_STATE}/expected-merge-args"
    cmp -s "${FIXTURE_STATE}/expected-merge-args" "${FIXTURE_STATE}/merge-base-args-4165" || fail "merge-base did not use the observed immutable pair"
    grep -Fq "output[summary]=pair: base=$(printf '%040d' 4)" "${FIXTURE_STATE}/mutation-args" || fail "published stale base"
    grep -Fxq -- '--repo' "${FIXTURE_STATE}/pr-args-4165" || fail "PR query omitted repository identity"
  fi
  if [ "${FIXTURE_TWO_PRS}" = 1 ]; then
    jq -e --arg base "$(printf '%040d' 6)" --arg head "$(printf '%040d' 5)" \
      '.pr_number == 4166 and .base_ref == "release/next" and .base_sha == $base and .head_sha == $head' \
      "${FIXTURE_STATE}/live-4166.json" >/dev/null || fail "second PR inherited the first pair"
    grep -Fxq 'repos/EffortlessMetrics/cargo-allow/git/ref/heads/release%2Fnext' "${FIXTURE_STATE}/ref-reads" || fail "base branch path was not encoded"
    if grep -Fxq 'rev-list' "${FIXTURE_STATE}/git-args-4166"; then fail "push SHA was treated as a PR synthetic subject"; fi
    grep -Fxq "head_sha=$(printf '%040d' 5)" "${FIXTURE_STATE}/mutation-4166.args" || fail "second PR publication used wrong head"
    if [ "${FIXTURE_FETCH_FAIL_PR}" = 4165 ]; then
      [ ! -e "${FIXTURE_STATE}/mutation-4165.args" ] || fail "failed first PR published"
    else
      jq -e '.pr_number == 4165 and .base_ref == "main"' "${FIXTURE_STATE}/live-4165.json" >/dev/null || fail "first PR not processed"
    fi
  fi
  if [ "${case_name}" = ancestor_success ]; then
    grep -Fxq -- '--head-delta-path' "${FIXTURE_STATE}/projector-args" || fail "missing bootstrap delta argument"
    grep -Fxq '.allow/review-dispositions/fixture.json' "${FIXTURE_STATE}/projector-args" || fail "missing complete bootstrap path"
    # Rename detection must be off, or a head can rename a file carrying a
    # valid record into the ledger and delete the original invisibly.
    grep -Fqx -- '--no-renames' "${FIXTURE_STATE}"/git-args-* || fail "bootstrap delta read must disable rename detection"
  fi
  if [ "${case_name}" = ancestor_rename_decomposed ]; then
    grep -Fxq '.allow/review-dispositions/fixture.json' "${FIXTURE_STATE}/projector-args" || fail "missing renamed record path"
    grep -Fxq 'src.rs' "${FIXTURE_STATE}/projector-args" || fail "decomposed rename source path was dropped"
  fi
  [ -z "$(find "${work}/tmp" -mindepth 1 -print -quit)" ] || fail "temporary projection leaked"
  printf 'ok %s\n' "${case_name}"
}

export FIXTURE_OUTPUT=json FIXTURE_CARGO_STATUS=0 FIXTURE_CONCLUSION=success FIXTURE_FILTER=.
export FIXTURE_LOOKUP_STATUS=0 FIXTURE_WRITE_STATUS=0 GITHUB_EVENT_NAME=pull_request
export FIXTURE_PR_STATUS=0 FIXTURE_MERGE_BASE_STATUS=0 FIXTURE_DIFF_STATUS=0 FIXTURE_MKTEMP_FAILURE=0
export FIXTURE_LEDGER=exact FIXTURE_ANCESTRY_STATUS=0 FIXTURE_DELTA_STATUS=0 FIXTURE_ENUMERATION_STATUS=0
export FIXTURE_OBJECT_PROBE_STATUS=0 FIXTURE_OBJECT_PROBE_STATUS_2=
export FIXTURE_BASE_ID=1 FIXTURE_FETCH_STATUS=0 FIXTURE_FETCH_FAIL_PR=none
export FIXTURE_OBJECT_MODE=valid FIXTURE_OBJECT_STATUS=0 FIXTURE_MERGE_BASE_OUTPUT=single
export FIXTURE_CHECKOUT_ID=7 FIXTURE_CHECKOUT_STATUS=0 FIXTURE_PARENT_MODE=valid FIXTURE_PARENT_STATUS=0
export FIXTURE_SUBJECT_TREE=4 FIXTURE_SUBJECT_TREE_STATUS=0 FIXTURE_MERGE_TREE=4 FIXTURE_MERGE_TREE_STATUS=0
export FIXTURE_PR_FILTER=. FIXTURE_READBACK_STATUS=0 FIXTURE_REF_STATUS=0 FIXTURE_REF_FILTER=. FIXTURE_REF_OUTPUT=json
export FIXTURE_MOVE=none FIXTURE_MOVE_AT=projector FIXTURE_REF_READBACK_STATUS=0 FIXTURE_TWO_PRS=0
check_runs='{"check_runs":[]}'
run_case create_success 0 POST 'published success'
# #4810: absence must fail even if a broken projector would claim success.
# Repeat against an existing failure to cover the historical push overwrite.
for event in pull_request push; do
  GITHUB_EVENT_NAME="$event"
  for ledger in missing wrong_subject; do
    FIXTURE_LEDGER="$ledger"
    # #4837: a push aggregate reports adapter health, so a per-PR typed
    # failure exits 0 there; the pull_request job still fails on it.
    expected=1
    [ "$event" = push ] && expected=0
    EXPECTED_CONCLUSION=failure run_case "${event}_${ledger}_denied" "$expected" POST 'published failure'
    check_runs='{"check_runs":[{"name":"review-readiness","id":42,"conclusion":"failure"}]}'
    EXPECTED_CONCLUSION=failure run_case "${event}_${ledger}_preserves_failure" "$expected" PATCH 'updated run 42 -> failure'
    check_runs='{"check_runs":[]}'
  done
  # Treat the PR ledger as data. Git must never interpret a record's
  # revision expression or a second JSON document as a reviewed commit.
  for ledger in symbolic multi_document; do
    FIXTURE_LEDGER="$ledger"
    EXPECTED_CONCLUSION=failure run_case "${event}_${ledger}_binding" "$expected" POST 'published failure'
    grep -Fq 'malformed review evidence' "${FIXTURE_STATE}/mutation-args" || fail "missing invalid binding diagnosis"
    [ ! -e "${FIXTURE_STATE}/probe-count" ] || fail "Git probed a non-commit binding"
    [ ! -e "${FIXTURE_STATE}/projector-called" ] || fail "invalid binding reached projector"
  done
  # Non-objects are invalid evidence. Field lookup on an array, number
  # or string must not turn a stale success into a silent publisher error.
  FIXTURE_LEDGER=non_object
  check_runs='{"check_runs":[{"name":"review-readiness","id":42,"conclusion":"success"}]}'
  i=0
  for FIXTURE_DOCUMENT in '[]' '5' '"scalar"' 'true' 'false' 'null'; do
    i=$((i + 1))
    EXPECTED_CONCLUSION=failure run_case "${event}_non_object_$i" "$expected" PATCH 'updated run 42 -> failure'
    grep -Fq 'malformed review evidence' "${FIXTURE_STATE}/mutation-args" || fail "missing non-object diagnosis"
    [ ! -e "${FIXTURE_STATE}/projector-called" ] || fail "non-object reached projector"
  done
  check_runs='{"check_runs":[]}'
done
GITHUB_EVENT_NAME=pull_request FIXTURE_LEDGER=exact
FIXTURE_CONCLUSION=neutral
EXPECTED_CONCLUSION=failure run_case retained_neutral_fails_closed 1 POST 'published failure'
check_runs='{"check_runs":[{"name":"review-readiness","id":42,"conclusion":"failure"}]}'
EXPECTED_CONCLUSION=failure run_case retained_neutral_preserves_failure 1 PATCH 'updated run 42 -> failure'
check_runs='{"check_runs":[]}'
FIXTURE_CONCLUSION=failure FIXTURE_CARGO_STATUS=1
run_case typed_failure 1 POST 'published failure'
FIXTURE_CONCLUSION=success FIXTURE_CARGO_STATUS=0
# An unrelated check must never receive the readiness update.
check_runs='{"check_runs":[{"name":"unrelated","id":17},{"name":"review-readiness","id":42}]}'
run_case update_success 0 PATCH 'updated run 42 -> success'
FIXTURE_WRITE_STATUS=22
run_case failed_patch 1 PATCH 'PATCH failed (exit 22)'
check_runs='{"check_runs":[]}'
run_case failed_post 1 POST 'POST failed (exit 22)'
FIXTURE_WRITE_STATUS=0 FIXTURE_LOOKUP_STATUS=23
run_case failed_lookup 1 none 'lookup failed (exit 23)'
FIXTURE_LOOKUP_STATUS=0
check_runs='{private-lookup-json-canary'
run_case malformed_lookup_json 1 none 'lookup failed'
check_runs='{"check_runs":[{"name":"review-readiness","id":"invalid"}]}'
run_case invalid_lookup_id 1 none 'lookup returned an invalid id'
check_runs='{"check_runs":[]}'
export FIXTURE_JQ_FAILURE=validate
run_case failed_jq_validation 1 none 'unusable projection'
FIXTURE_JQ_FAILURE=conclusion
run_case failed_jq_conclusion 1 none 'could not read validated projection'
FIXTURE_JQ_FAILURE=summary
run_case failed_jq_summary 1 none 'could not read validated projection'
FIXTURE_JQ_FAILURE=none
FIXTURE_PR_STATUS=28
run_case input_failed_pr_read 1 none 'PR snapshot read failed (exit 28)'
FIXTURE_PR_STATUS=0 FIXTURE_JQ_FAILURE=snapshot
run_case input_failed_snapshot_parse 1 none 'invalid PR snapshot'
FIXTURE_JQ_FAILURE=none FIXTURE_MERGE_BASE_STATUS=29
run_case input_failed_merge_base 1 none 'merge-base read failed (exit 29)'
FIXTURE_MERGE_BASE_STATUS=0 FIXTURE_DIFF_STATUS=29
run_case input_failed_diff 1 none 'diff digest read failed (exit 29)'
FIXTURE_DIFF_STATUS=0 FIXTURE_JQ_FAILURE=live
run_case input_failed_live_json 1 none 'could not create live input'
FIXTURE_JQ_FAILURE=none FIXTURE_MKTEMP_FAILURE=1
run_case input_failed_live_temp 1 none 'could not allocate live input'
FIXTURE_MKTEMP_FAILURE=2
run_case input_failed_projection_temp 1 none 'could not allocate projection output'
FIXTURE_MKTEMP_FAILURE=0
FIXTURE_LEDGER=ancestor
run_case ancestor_success 0 POST 'published success'
export FIXTURE_DELTA_MODE=rename
run_case ancestor_rename_decomposed 0 POST 'published success'
FIXTURE_DELTA_MODE=
# A stale record must not shadow a valid exact-head record: the exact
# match wins, and the unreachable failure only fires when no current
# record exists.
FIXTURE_LEDGER=stale_and_exact FIXTURE_OBJECT_PROBE_STATUS=1 FIXTURE_CONCLUSION=success
run_case stale_and_exact_selects_exact 0 POST 'published success'
FIXTURE_OBJECT_PROBE_STATUS=0
# #4789: a disposition bound to a commit the checkout does not hold must
# publish a failure, never stay silent, and must not be read as an
# instrument failure.
FIXTURE_LEDGER=ancestor FIXTURE_OBJECT_PROBE_STATUS=1 FIXTURE_CONCLUSION=failure
run_case unreachable_disposition_publishes_failure 1 POST 'published failure'
grep -Fq 'a fresh exact-head review and rebind are required' \
  "${work}/unreachable_disposition_publishes_failure/mutation-args" || fail "unreachable binding did not ask for a rebind"
FIXTURE_OBJECT_PROBE_STATUS=127
run_case input_failed_disposition_probe 1 none 'disposition object probe failed (exit 127)'
FIXTURE_OBJECT_PROBE_STATUS=0 FIXTURE_CONCLUSION=success
FIXTURE_ANCESTRY_STATUS=1 FIXTURE_CONCLUSION=neutral
EXPECTED_CONCLUSION=failure run_case nonancestor_is_missing 1 POST 'published failure'
FIXTURE_ANCESTRY_STATUS=2 FIXTURE_CONCLUSION=success
run_case input_failed_ancestry 1 none 'ancestry read failed (exit 2)'
FIXTURE_ANCESTRY_STATUS=0 FIXTURE_JQ_FAILURE=candidate
run_case input_failed_candidate_binding 1 none 'could not read candidate disposition binding'
FIXTURE_JQ_FAILURE=selected
run_case input_failed_selected_binding 1 none 'could not read selected disposition binding'
FIXTURE_JQ_FAILURE=none FIXTURE_DELTA_STATUS=29
run_case input_failed_partial_bootstrap_delta 1 none 'disposition delta read failed (exit 29)'
# A binding that vanishes between the probe and the delta read is the same
# stale-record classification, not an instrument failure.
FIXTURE_DELTA_STATUS=128 FIXTURE_OBJECT_PROBE_STATUS_2=1 FIXTURE_CONCLUSION=failure
run_case unreachable_delta_publishes_failure 1 POST 'published failure'
# A present commit whose tree is unreadable also makes the delta read exit
# 128, but that is a broken instrument, not stale evidence: publish nothing.
FIXTURE_DELTA_STATUS=128 FIXTURE_OBJECT_PROBE_STATUS_2=0 FIXTURE_CONCLUSION=success
run_case present_commit_unreadable_tree_is_instrument_failure 1 none 'disposition delta read failed (exit 128)'
FIXTURE_DELTA_STATUS=0 FIXTURE_OBJECT_PROBE_STATUS_2= FIXTURE_CONCLUSION=success
FIXTURE_DELTA_STATUS=0 FIXTURE_LEDGER=exact

FIXTURE_OUTPUT=empty FIXTURE_CARGO_STATUS=101
run_case failed_cargo_empty 1 none 'unusable projection (projector exit 101)'
FIXTURE_CARGO_STATUS=0
run_case empty_output 1 none 'unusable projection (projector exit 0)'
FIXTURE_OUTPUT=invalid
run_case invalid_json 1 none 'unusable projection'
FIXTURE_OUTPUT=multiple
run_case multiple_documents 1 none 'unusable projection'
FIXTURE_OUTPUT=json FIXTURE_CARGO_STATUS=1
run_case failed_cargo_success_json 1 none 'unusable projection (projector exit 1)'
FIXTURE_CARGO_STATUS=101 FIXTURE_CONCLUSION=failure
run_case crashed_cargo_failure_json 1 none 'unusable projection (projector exit 101)'
FIXTURE_CARGO_STATUS=0
run_case zero_exit_failure_json 1 none 'unusable projection'
FIXTURE_CONCLUSION=success

for mutation in \
  '.conclusion = ""' '.conclusion = "cancelled"' 'del(.conclusion)' \
  '.conclusion_reasons = []' '.conclusion_reasons = [null]' \
  '.conclusion_reasons = [" "]' 'del(.conclusion_reasons)' \
  '.schema_id = "unknown"' '.schema_version = 2' \
  '.check_context = "other"' 'del(.binding)' '.binding.head_sha = "stale"' \
  'del(.binding.disposition_identity)' '.event = "opened"' '.repository = "other"' \
  '.pr_number = 1' 'del(.required_posture)' 'del(.stale_green_invalidated)' \
  'del(.head_ledger_bootstrap)' 'del(.claim_boundary)' '[]' 'null'; do
  FIXTURE_FILTER="${mutation}"
  run_case "invalid_envelope_${mutation//[^a-zA-Z0-9]/_}" 1 none 'unusable projection'
done
# Preserve the typed conclusion and pair even when a diagnostic carrying
# input data would exceed the check summary or the OS argument limit.
FIXTURE_FILTER='.conclusion_reasons += [("x" * 150000)]'
FIXTURE_CONCLUSION=failure FIXTURE_CARGO_STATUS=1
run_case long_typed_failure 1 POST 'published failure'
grep -Fq 'reason shortened' "${FIXTURE_STATE}/mutation-args" || fail "missing truncation notice"
[ "$(wc -c <"${FIXTURE_STATE}/mutation-args")" -lt 12000 ] || fail "summary too long"
FIXTURE_CONCLUSION=success FIXTURE_CARGO_STATUS=0
FIXTURE_FILTER=.
GITHUB_EVENT_NAME=push FIXTURE_WRITE_STATUS=22
run_case push_publication_failure 1 POST 'POST failed (exit 22)'
FIXTURE_WRITE_STATUS=0
run_case push_success 0 POST 'published success'
# A delayed or retried push can observe a newly reviewed head. The record
# must come from that head, even if the checkout is missing it or disagrees.
export FIXTURE_PUSH_INPUT=head_only
run_case push_head_record 0 POST 'published success'
FIXTURE_PUSH_INPUT=conflicting_base
run_case push_ignores_checkout 0 POST 'published success'
FIXTURE_PUSH_INPUT=duplicate
EXPECTED_CONCLUSION=failure run_case push_duplicate_blobs 0 POST 'published failure'
grep -Fq 'ambiguous retained dispositions' "${FIXTURE_STATE}/mutation-args" || fail "identical blobs collapsed"
grep -Fq "record-2-$(printf '%040d' 2).json" "${FIXTURE_STATE}/mutation-args" || fail "missing blob identity"
FIXTURE_PUSH_INPUT=three
EXPECTED_CONCLUSION=failure run_case push_bounded_diagnostics 0 POST 'published failure'
grep -Fq 'exact=3' "${FIXTURE_STATE}/mutation-args" || fail "missing duplicate count"
if grep -Fq 'record-3-' "${FIXTURE_STATE}/mutation-args"; then fail "listed every duplicate"; fi
FIXTURE_PUSH_INPUT=base_only
EXPECTED_CONCLUSION=failure run_case push_rejects_base_record 0 POST 'published failure'
for input in link oversized; do
  FIXTURE_PUSH_INPUT="$input"
  EXPECTED_CONCLUSION=failure run_case "push_invalid_$input" 0 POST 'published failure'
  grep -Fq 'regular JSON file of at most 8 MiB' "${FIXTURE_STATE}/mutation-args" || fail "missing size and type diagnostic"
  if grep -Fxq cat-file "${FIXTURE_STATE}/git-args-4165"; then fail "read invalid blob"; fi
done
for input in aggregate_bytes aggregate_count oversized_tree; do
  FIXTURE_PUSH_INPUT="$input"
  EXPECTED_CONCLUSION=failure run_case "push_invalid_$input" 0 POST 'published failure'
  grep -Fq '4096 records and 32 MiB total' "${FIXTURE_STATE}"/mutation-args || fail "missing ledger limits"
  if grep -Fxq cat-file "${FIXTURE_STATE}"/git-args-4165; then fail "copied from oversized ledger"; fi
done
# Exactly four 8 MiB entries fit. Their fixture contents are deliberately
# short, so acquisition must reach the byte check and publish nothing.
FIXTURE_PUSH_INPUT=at_byte_limit
run_case input_push_at_byte_limit 1 none 'could not acquire PR review records'
grep -Fxq cat-file "${FIXTURE_STATE}"/git-args-4165 || fail "rejected ledger at byte limit"
for input in partial_tree partial_blob truncated_tree short_blob; do
  FIXTURE_PUSH_INPUT="$input"
  run_case "input_push_$input" 1 none 'could not acquire PR review records'
done
unset FIXTURE_PUSH_INPUT
# #4837: a push to main must not fail the job for a per-PR typed
# failure. The PR's own published context still carries failure.
GITHUB_EVENT_NAME=push FIXTURE_CONCLUSION=failure FIXTURE_CARGO_STATUS=1
EXPECTED_CONCLUSION=failure run_case push_typed_failure_exits_zero 0 POST 'published failure'
FIXTURE_CONCLUSION=success FIXTURE_CARGO_STATUS=0
# #4837: an instrument failure on any PR still fails the push job.
GITHUB_EVENT_NAME=push FIXTURE_PR_STATUS=28
run_case push_instrument_failure_exits_one 1 none 'PR snapshot read failed (exit 28)'
FIXTURE_PR_STATUS=0
FIXTURE_ENUMERATION_STATUS=26
run_case input_failed_push_enumeration 1 none 'open PR enumeration failed (exit 26)'

FIXTURE_ENUMERATION_STATUS=0 GITHUB_EVENT_NAME=pull_request
FIXTURE_BASE_ID=4
run_case historical_base 0 POST 'published success'
FIXTURE_BASE_ID=1 FIXTURE_REF_OUTPUT=missing
run_case input_missing_ref_404 1 none 'base ref read failed (exit 1)'
FIXTURE_REF_OUTPUT=malformed
run_case input_malformed_ref_json 1 none 'invalid base ref'
FIXTURE_REF_OUTPUT=json FIXTURE_REF_STATUS=24
run_case input_partial_ref_failure 1 none 'base ref read failed (exit 24)'
FIXTURE_REF_STATUS=0
for mutation in '[]' 'null' '.ref = "refs/heads/main-other"' '.object.type = "tag"' '.object.sha = "bad"' 'del(.object)' '., .'; do
  FIXTURE_REF_FILTER="$mutation"
  run_case "input_invalid_ref_${mutation//[^a-zA-Z0-9]/_}" 1 none 'invalid base ref'
done
FIXTURE_REF_FILTER=.
FIXTURE_FETCH_STATUS=29
run_case input_failed_fetch_with_cached_objects 1 none 'object fetch failed (exit 29)'
FIXTURE_FETCH_STATUS=0
for mode in missing wrong; do
  FIXTURE_OBJECT_MODE="$mode"
  run_case "input_${mode}_commit_object" 1 none 'commit object'
done
FIXTURE_OBJECT_MODE=valid FIXTURE_OBJECT_STATUS=29
run_case input_partial_commit_failure 1 none 'commit object'
FIXTURE_OBJECT_STATUS=0
for mode in empty multiple; do
  FIXTURE_MERGE_BASE_OUTPUT="$mode"
  run_case "input_${mode}_merge_base" 1 none 'merge-base'
done
FIXTURE_MERGE_BASE_OUTPUT=single
PR_HEAD_SHA="$(printf '%040d' 8)"
run_case input_stale_event_head 1 none 'event head'
PR_HEAD_SHA="$(printf '%040d' 2)"
FIXTURE_CHECKOUT_ID=8
run_case input_stale_checkout 1 none 'checkout subject'
FIXTURE_CHECKOUT_ID=7 FIXTURE_CHECKOUT_STATUS=29
run_case input_partial_checkout_read 1 none 'checkout subject'
FIXTURE_CHECKOUT_STATUS=0
for mode in base head one three; do
  FIXTURE_PARENT_MODE="$mode"
  run_case "input_wrong_synthetic_${mode}" 1 none 'synthetic parents'
done
FIXTURE_PARENT_MODE=valid FIXTURE_PARENT_STATUS=29
run_case input_partial_parent_read 1 none 'synthetic parents'
FIXTURE_PARENT_STATUS=0
for mutation in '.state = "CLOSED"' '.headRefOid = "bad"' '., .'; do
  FIXTURE_PR_FILTER="$mutation"
  run_case "input_invalid_pr_${mutation//[^a-zA-Z0-9]/_}" 1 none 'invalid PR snapshot'
done
FIXTURE_PR_FILTER=.
for movement in base base_ref head_ref head draft closed; do
  FIXTURE_MOVE="$movement"
  run_case "moved_${movement}_after_projection" 1 none 'no check published'
done
FIXTURE_MOVE_AT=lookup
for method in POST PATCH; do
  if [ "$method" = PATCH ]; then
    check_runs='{"check_runs":[{"name":"review-readiness","id":42}]}'
  fi
  for movement in base base_ref head_ref head draft closed; do
    FIXTURE_MOVE="$movement"
    run_case "moved_${movement}_after_${method}_lookup" 1 none 'no check published'
  done
done
check_runs='{"check_runs":[]}'
FIXTURE_MOVE=none FIXTURE_MOVE_AT=projector FIXTURE_READBACK_STATUS=29
run_case partial_pr_readback_failure 1 none 'PR snapshot read failed (exit 29)'
FIXTURE_READBACK_STATUS=0 FIXTURE_REF_READBACK_STATUS=29
run_case partial_ref_readback_failure 1 none 'base ref read failed (exit 29)'
FIXTURE_REF_READBACK_STATUS=0 FIXTURE_CONCLUSION=failure
for ledger in malformed ambiguous missing; do
  FIXTURE_LEDGER="$ledger" FIXTURE_MOVE_AT=lookup FIXTURE_MOVE=base
  run_case "${ledger}_failure_fenced" 1 none 'no check published'
  FIXTURE_MOVE=none
  run_case "${ledger}_failure_current" 1 POST 'published failure'
done
FIXTURE_LEDGER=exact FIXTURE_CONCLUSION=success FIXTURE_MOVE_AT=projector
GITHUB_EVENT_NAME=push FIXTURE_TWO_PRS=1
PR_HEAD_SHA="$(printf '%040d' 9)"
run_case push_two_independent_pairs 0 POST 'published success'
FIXTURE_FETCH_FAIL_PR=4165
run_case push_first_failed_second_succeeds 1 POST 'published success'
# #3844: the disposition digest must use the pinned v2 recipe. Assert the
# recorded producer contract from the last success case: the git diff
# invocation carries every pinned knob, and the live input carries the
# sha256:v2: label.
digest_args_file="${work}/push_success/git-args-4165"
live_args_file="${work}/push_success/jq-args-live"
[ -f "${digest_args_file}" ] || { echo 'review-readiness: missing recorded git args for the digest contract' >&2; exit 1; }
for knob in 'diff.algorithm=histogram' 'diff.renames=true' 'diff.noprefix=false' 'core.autocrlf=false' '--no-ext-diff' '--no-textconv' '--binary' '--full-index' '-U3'; do
  grep -q -- "${knob}" "${digest_args_file}" || {
    echo "review-readiness: pinned digest recipe missing ${knob}" >&2
    exit 1
  }
done
grep -q -- 'sha256:v2:' "${live_args_file}" || {
  echo 'review-readiness: live input does not carry the sha256:v2: digest label' >&2
  exit 1
}

# Merge-group identity is fail-closed. A unique gh-readonly-queue ref
# still has to be the two-parent merge of that pull request. A bad ref
# publishes failure on the queue commit and does not call the projector.
FIXTURE_TWO_PRS=0 FIXTURE_FETCH_FAIL_PR=none FIXTURE_MOVE=none
FIXTURE_MOVE_AT=projector FIXTURE_CONCLUSION=success FIXTURE_LEDGER=exact
GITHUB_EVENT_NAME=merge_group
PR_NUMBER=""
PR_HEAD_SHA="$(printf '%040d' 7)"
# These names are new. Assigning them without export leaves the child
# adapter with an empty queue identity, which must fail closed.
export MERGE_GROUP_HEAD_SHA MERGE_GROUP_HEAD_REF MERGE_GROUP_BASE_SHA MERGE_GROUP_BASE_REF
MERGE_GROUP_HEAD_SHA="$(printf '%040d' 7)"
MERGE_GROUP_BASE_REF=refs/heads/main
MERGE_GROUP_BASE_SHA="$(printf '%040d' 1)"
MERGE_GROUP_HEAD_REF="gh-readonly-queue/main/pr-4165-$(printf '%040d' 1)"
run_case merge_group_exact_pr 0 POST 'published success'
FIXTURE_LEDGER=missing
EXPECTED_CONCLUSION=failure run_case merge_group_missing_denied 1 POST 'published failure'
grep -Fq "head_sha=$(printf '%040d' 7)" "${work}/merge_group_missing_denied/mutation-args" || fail 'absence attached to PR rather than queue subject'
FIXTURE_LEDGER=wrong_subject
EXPECTED_CONCLUSION=failure run_case merge_group_wrong_subject_denied 1 POST 'published failure'
FIXTURE_LEDGER=exact
FIXTURE_CONCLUSION=neutral
EXPECTED_CONCLUSION=failure run_case merge_group_neutral_denied 1 POST 'published failure'
FIXTURE_CONCLUSION=success
grep -Fq "head_sha=$(printf '%040d' 7)" "${work}/merge_group_exact_pr/mutation-args" || {
  echo 'review-readiness: merge group check was not published on the queue commit' >&2
  exit 1
}
grep -Fq "queue subject: $(printf '%040d' 7)" "${work}/merge_group_exact_pr/mutation-args" || {
  echo 'review-readiness: merge group summary omitted the queue subject' >&2
  exit 1
}
grep -Fq "reviewed head: $(printf '%040d' 2)" "${work}/merge_group_exact_pr/mutation-args" || {
  echo 'review-readiness: merge group summary omitted the reviewed head' >&2
  exit 1
}
grep -Fq -- '--event' "${work}/merge_group_exact_pr/projector-args" || {
  echo 'review-readiness: merge group did not reach the projector' >&2
  exit 1
}
grep -Fxq 'checks_requested' "${work}/merge_group_exact_pr/projector-args" || {
  echo 'review-readiness: merge group event was relabeled' >&2
  exit 1
}
jq -e --arg head "$(printf '%040d' 2)" '.head_sha == $head and .pr_number == 4165' \
  "${work}/merge_group_exact_pr/live-4165.json" >/dev/null || {
  echo 'review-readiness: merge group evaluated the queue SHA as the reviewed head' >&2
  exit 1
}
run_queue_rejection() {
  local case_name="$1"
  local result=0
  export FIXTURE_STATE="${work}/${case_name}"
  mkdir -p "${FIXTURE_STATE}"
  printf '%s\n' "${check_runs}" >"${FIXTURE_STATE}/check-runs.json"
  (
    cd "${work}/repo"
    bash "${ROOT}/scripts/project-review-readiness.sh"
  ) >"${FIXTURE_STATE}/log" 2>&1 || result=$?
  [ "${result}" -eq 1 ] || {
    echo "review-readiness: ${case_name} exit ${result}, expected 1" >&2
    exit 1
  }
  grep -Fq 'fails closed' "${FIXTURE_STATE}/log" || {
    echo "review-readiness: ${case_name} did not fail closed" >&2
    exit 1
  }
  [ ! -e "${FIXTURE_STATE}/projector-called" ] || {
    echo "review-readiness: ${case_name} reached the projector" >&2
    exit 1
  }
  grep -Fxq POST "${FIXTURE_STATE}/mutation-args" || {
    echo "review-readiness: ${case_name} did not publish a check" >&2
    exit 1
  }
  grep -Fq 'conclusion=failure' "${FIXTURE_STATE}/mutation-args" || {
    echo "review-readiness: ${case_name} did not publish failure" >&2
    exit 1
  }
  grep -Fq "head_sha=$(printf '%040d' 7)" "${FIXTURE_STATE}/mutation-args" || {
    echo "review-readiness: ${case_name} did not attach the failure to the queue commit" >&2
    exit 1
  }
  if grep -Eq 'private-.*-canary' "${FIXTURE_STATE}/log"; then
    echo "review-readiness: ${case_name} leaked a tool payload" >&2
    exit 1
  fi
}
# A typed failure on a proven queue commit keeps its disposition
# reason. The generic identity failure must not overwrite it.
FIXTURE_CONCLUSION=failure FIXTURE_CARGO_STATUS=1
run_case merge_group_typed_failure 1 POST 'published failure'
grep -Fq 'fixture typed result' "${work}/merge_group_typed_failure/mutation-args" || {
  echo 'review-readiness: merge group typed failure was replaced' >&2
  exit 1
}
grep -Fq "head_sha=$(printf '%040d' 7)" "${work}/merge_group_typed_failure/mutation-args" || {
  echo 'review-readiness: merge group typed failure left the queue commit' >&2
  exit 1
}
FIXTURE_CONCLUSION=success FIXTURE_CARGO_STATUS=0
PR_NUMBER=9999
run_queue_rejection merge_group_conflicting_number
PR_NUMBER=""
MERGE_GROUP_HEAD_REF="gh-readonly-queue/main/not-a-pr"
run_queue_rejection merge_group_ambiguous_ref
MERGE_GROUP_HEAD_REF="gh-readonly-queue/other/pr-4165-$(printf '%040d' 1)"
run_queue_rejection merge_group_wrong_base
MERGE_GROUP_HEAD_REF="gh-readonly-queue/main/pr-4165-$(printf '%040d' 1)"
FIXTURE_PARENT_MODE=three
run_queue_rejection merge_group_not_two_parent
# SQUASH queue subject: one parent whose tree equals the three-way merge
# of the queue base and the PR head is accepted.
FIXTURE_PARENT_MODE=one FIXTURE_SUBJECT_TREE=4 FIXTURE_MERGE_TREE=4
run_case merge_group_squash_exact 0 POST 'published success'
grep -Fq "head_sha=$(printf '%040d' 7)" "${work}/merge_group_squash_exact/mutation-args" || {
  echo 'review-readiness: squash queue check was not published on the queue commit' >&2
  exit 1
}
grep -Fq "merge-tree --write-tree $(printf '%040d' 1) $(printf '%040d' 2)" \
  "${work}/merge_group_squash_exact/merge-tree-args" || {
  echo 'review-readiness: squash queue check did not merge the base and the head' >&2
  exit 1
}
# A batched group's G is a squash of several PRs, so its tree is not the
# one-PR three-way merge. The payload does not name the members, so the
# adapter fails closed with a distinct batched-group reason rather than a
# candidate-defect message.
FIXTURE_SUBJECT_TREE=4 FIXTURE_MERGE_TREE=5
run_queue_rejection merge_group_batched
grep -Fq 'batched merge group; single-PR proof not applicable' "${work}/merge_group_batched/log" || {
  echo 'review-readiness: batched merge group did not name its distinct reason' >&2
  exit 1
}
# A sole parent that is not the event base must be rejected even when the tree
# happens to equal the one-PR three-way merge: the parent identity is a second
# guard, not a substitute for the content proof. A batched squash entry is
# built on the preceding queue commit, so it shares this shape; the payload
# names only the group, so the message names both cases and the batch is
# rejected as unprovable rather than as a single-PR defect.
FIXTURE_PARENT_MODE=foreign FIXTURE_SUBJECT_TREE=4 FIXTURE_MERGE_TREE=4
run_queue_rejection merge_group_squash_foreign_parent
grep -Fq 'squash queue subject parent is not the event base (batched or foreign group)' "${work}/merge_group_squash_foreign_parent/log" || {
  echo 'review-readiness: foreign squash parent did not name the parent guard' >&2
  exit 1
}
# A base that moved after the queue event must be rejected even when the tree
# still matches, because the proof would otherwise bind a stale subject to the
# newer base.
FIXTURE_PARENT_MODE=one FIXTURE_SUBJECT_TREE=4 FIXTURE_MERGE_TREE=4
MERGE_GROUP_BASE_SHA="$(printf '%040d' 3)"
MERGE_GROUP_HEAD_REF="gh-readonly-queue/main/pr-4165-$(printf '%040d' 3)"
run_queue_rejection merge_group_moved_base
grep -Fq 'base moved since the queue event' "${work}/merge_group_moved_base/log" || {
  echo 'review-readiness: moved base did not name the base guard' >&2
  exit 1
}
MERGE_GROUP_HEAD_REF="gh-readonly-queue/main/pr-4165-$(printf '%040d' 1)"
MERGE_GROUP_BASE_SHA="$(printf '%040d' 1)"
FIXTURE_PARENT_MODE=valid FIXTURE_SUBJECT_TREE=4 FIXTURE_MERGE_TREE=4

printf 'all review-readiness adapter characterization checks passed\n'
