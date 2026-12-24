#!/usr/bin/env bash
# Isolated local-registry install of the exact cargo-allow candidate
# (#2925). Consumes the typed candidate artifact produced by
# exact-candidate-package-candidate.py, builds an isolated classic local
# registry, installs `cargo-allow --locked --offline` with a fresh Cargo
# home while the workspace crates/ tree is denied, compares the actual
# resolved graph against the candidate rows, and emits the typed
# cargo-allow.isolated-install.v2 receipt.
#
# No tag, upload, publication, or live registry change occurs. The
# EXIT trap attempts to restore the checkout and preserves it on conflict.

set -euo pipefail

CDPATH= cd -P -- "$(dirname "${BASH_SOURCE[0]}")/.."
ROOT="$PWD"
# At the root of a worktree Git prints true and an empty prefix. Comparing
# absolute paths would reject Git Bash's /c/... spelling of a native C:/... path.
if ! position="$(git rev-parse --is-inside-work-tree --show-prefix)" || [[ "$position" != true ]]; then
    echo "Run the isolated install from its own checkout" >&2
    exit 1
fi
CANDIDATE_ARTIFACT="${CANDIDATE_ARTIFACT:-target/exact-candidate-package-candidate/package-candidate-v2.json}"
PACKAGES_DIR="${PACKAGES_DIR:-target/exact-candidate-package-set/packages}"
OUTPUT_DIR="${OUTPUT_DIR:-${ISOLATED_INSTALL_DIR:-target/exact-candidate-isolated-install}}"

source "$ROOT/scripts/candidate-harness-fields.sh"

# Later stages change the working directory; pin every cross-stage input to
# an absolute path so relative defaults cannot silently break.
case "$CANDIDATE_ARTIFACT" in /*|?:/*) ;; *) CANDIDATE_ARTIFACT="$ROOT/$CANDIDATE_ARTIFACT" ;; esac
case "$PACKAGES_DIR" in /*|?:/*) ;; *) PACKAGES_DIR="$ROOT/$PACKAGES_DIR" ;; esac
case "$OUTPUT_DIR" in /*|?:/*) ;; *) OUTPUT_DIR="$ROOT/$OUTPUT_DIR" ;; esac

lifecycle="scripts/candidate-harness-owned-dir.py"
python3 "$lifecycle" prepare-run --lane install --repository "$ROOT" --path "$OUTPUT_DIR"
consumed_rows="$OUTPUT_DIR/consumed-rows.json"
args_file="$OUTPUT_DIR/candidate-args.txt"
python3 - "$CANDIDATE_ARTIFACT" "$PACKAGES_DIR" "$consumed_rows" <<'PY'
import hashlib
import json
import sys
from pathlib import Path

artifact_path = Path(sys.argv[1])
packages_dir = Path(sys.argv[2])
artifact = json.loads(artifact_path.read_text(encoding="utf-8"))
rows = artifact["rows"]
if not rows:
    raise SystemExit("candidate artifact has no rows")
out = []
for row in rows:
    name = row["cargo_package_name"]
    version = row["cargo_package_version"]
    crate = packages_dir / f"{name}-{version}.crate"
    if not crate.is_file():
        raise SystemExit(f"packaged crate missing: {crate.name}")
    digest = hashlib.sha256(crate.read_bytes()).hexdigest()
    if row.get("crate_digest") and row["crate_digest"] != f"sha256:{digest}":
        raise SystemExit(
            f"crate digest drift for {name}: artifact {row['crate_digest']} actual sha256:{digest}"
        )
    out.append({
        "cargo_package_name": name,
        "cargo_package_version": version,
        "crate_digest": f"sha256:{digest}",
        "crate_path": str(crate),
    })
Path(sys.argv[3]).write_text(
    json.dumps(out, indent=2) + "\n", encoding="utf-8"
)
print(f"consumed {len(out)} candidate rows with digest agreement")
PY

CANDIDATE_VERSION="$(python3 -c 'import json,sys;print(json.load(sys.stdin)["root_package_version"])' < "$CANDIDATE_ARTIFACT")"

test_root_json="$(python3 "$lifecycle" allocate --root "${TMPDIR:-/tmp}" --purpose exact-candidate-isolated-install-test-root)"
read_owned_fields "${test_root_json}" test_root test_root_token
work_json="$(python3 "$lifecycle" allocate --root "$test_root" --purpose exact-candidate-isolated-install)"
read_owned_fields "${work_json}" work_parent work_token
offline_root="${work_parent}/offline"
extracted_root="${work_parent}/extracted"
registry="${work_parent}/registry"
warm_home="${work_parent}/warm-home"
install_home="${offline_root}/install-cargo-home"
install_root="${offline_root}/install"
mkdir -p "$offline_root" "$extracted_root" "$registry" "$warm_home"

crates_path="${ROOT}/crates"
# Keep the original checkout on the same filesystem and outside every
# removable tree. A failed restore must preserve both paths for recovery.
crates_stash="${ROOT}/crates.cargo-allow-stash-${work_token:0:16}"

restore_source_checkout() {
    if [[ -e "$crates_stash" || -L "$crates_stash" ]]; then
        if ! python3 "$lifecycle" restore --stash "$crates_stash" --destination "$crates_path"; then
            printf 'Restore refused. Keep both paths and inspect %s before restoring %s.\n' \
                "$crates_stash" "$crates_path" >&2
            return 1
        fi
    fi
}
cleanup_all() {
    local status=$?
    trap - EXIT
    restore_source_checkout || status=1
    python3 "$lifecycle" remove --root "$test_root" --path "$work_parent" \
        --purpose exact-candidate-isolated-install --token "$work_token" || exit 1
    python3 "$lifecycle" remove --root "${TMPDIR:-/tmp}" --path "$test_root" \
        --purpose exact-candidate-isolated-install-test-root --token "$test_root_token" || exit 1
    exit "$status"
}
trap cleanup_all EXIT

echo "isolated-install: extracting candidate crates outside the workspace"
python3 - "$PACKAGES_DIR" "$extracted_root" "$consumed_rows" <<'PY'
import io
import json
import sys
import tarfile
from pathlib import Path

packages_dir = Path(sys.argv[1])
extracted_root = Path(sys.argv[2])
rows = json.loads(Path(sys.argv[3]).read_text(encoding="utf-8"))
for row in rows:
    crate = packages_dir / f"{row['cargo_package_name']}-{row['cargo_package_version']}.crate"
    with tarfile.open(crate, "r:gz") as archive:
        archive.extractall(extracted_root, filter="data")
print(f"extracted {len(rows)} crates into {extracted_root.name}")
PY

extracted_bin_pkg="${extracted_root}/cargo-allow-${CANDIDATE_VERSION}"
if [ ! -d "$extracted_bin_pkg" ]; then
    echo "extracted root package missing: $extracted_bin_pkg" >&2
    exit 1
fi

echo "isolated-install: warming external dependencies through a patched fetch"
saved_lock="${work_parent}/extracted-Cargo.lock"
cp "${extracted_bin_pkg}/Cargo.lock" "$saved_lock"
candidate_args=()
python3 - "$consumed_rows" <<'PY' | tr -d '\015' > "$args_file"
import json
import sys
from pathlib import Path
rows = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
for row in rows:
    print(f"--candidate {row['cargo_package_name']}={row['cargo_package_version']}")
PY
{
    echo '[patch.crates-io]'
    while read -r flag name_version; do
        candidate_args+=("$flag" "$name_version")
        name="${name_version%%=*}"
        version="${name_version#*=}"
        path_literal="$(cargo_toml_path "$extracted_root/$name-$version")"
        printf '%s = { path = %s }\n' "$name" "$path_literal"
    done < "$args_file"
} > "${warm_home}/config.toml"
# The patch rewrites path vs registry lock entries by design; the packaged
# lock is restored afterward so the decisive install stays checksum-aligned.
(
    cd "${extracted_bin_pkg}"
    CARGO_HOME="$warm_home" cargo fetch
)
cp "$saved_lock" "${extracted_bin_pkg}/Cargo.lock"

echo "isolated-install: assembling the isolated local registry"
python3 scripts/exact-candidate-assemble-local-registry.py \
    --lockfile "$saved_lock" \
    --cargo-home "$warm_home" \
    --packages-dir "$PACKAGES_DIR" \
    --output "$registry" \
    "${candidate_args[@]}"
registry_index_digest="$(python3 - "$registry" <<'PY'
import hashlib
import sys
from pathlib import Path

registry = Path(sys.argv[1])
lines = b""
for path in sorted((registry / "index").rglob("*")):
    if path.is_file():
        lines += path.read_bytes()
print("sha256:" + hashlib.sha256(lines).hexdigest())
PY
)"
echo "isolated-install: binding registry index checksums to the consumed rows"
python3 - "$registry" "$consumed_rows" <<'PY'
import json
import sys
from pathlib import Path

registry = Path(sys.argv[1])
rows_path = Path(sys.argv[2])
rows = json.loads(rows_path.read_text(encoding="utf-8"))
checksums = {}
for path in sorted((registry / "index").rglob("*")):
    if not path.is_file():
        continue
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        entry = json.loads(line)
        checksums[(entry["name"], entry["vers"])] = entry["cksum"]
for row in rows:
    key = (row["cargo_package_name"], row["cargo_package_version"])
    if key not in checksums:
        raise SystemExit(f"registry index has no row for {key[0]} {key[1]}")
    row["index_checksum"] = checksums[key]
rows_path.write_text(json.dumps(rows, indent=2) + "\n", encoding="utf-8")
print(f"bound {len(rows)} index checksums")
PY

echo "isolated-install: denying the workspace source checkout"
python3 "$lifecycle" restore --stash "$crates_path" --destination "$crates_stash"
if [ -d "$crates_path" ]; then
    echo "workspace crates/ tree is still present after denial" >&2
    exit 1
fi

echo "isolated-install: installing from the isolated registry with a fresh Cargo home"
mkdir -p "$install_home"
{
    echo '[source.crates-io]'
    echo 'replace-with = "candidate-local-registry"'
    echo ''
    echo '[source.candidate-local-registry]'
    printf 'local-registry = '
    cargo_toml_path "$registry"
} > "${install_home}/config.toml"
set +e
CARGO_HOME="$install_home" CARGO_TARGET_DIR="${offline_root}/target" \
    cargo install --path "${extracted_bin_pkg}" --locked --root "${install_root}" --force --offline
install_exit=$?
set -e

restore_source_checkout
if [ -d "$crates_path" ] && [ ! -d "$crates_stash" ]; then
    :
else
    echo "workspace source checkout was not restored" >&2
    exit 1
fi
if [ "$install_exit" -ne 0 ]; then
    echo "isolated install failed with exit $install_exit" >&2
    exit 1
fi

installed_bin="${install_root}/bin/cargo-allow"
# MSYS stat aliases the .exe name, so probe the .exe first; native python
# opens the real file name.
if [ -f "${installed_bin}.exe" ]; then
    installed_bin="${installed_bin}.exe"
fi
installed_version_output="$(CARGO_HOME="$install_home" "$installed_bin" --version)"
echo "isolated-install: installed binary reports ${installed_version_output}"
case "$installed_version_output" in
    *"cargo-allow ${CANDIDATE_VERSION}"*) ;;
    *) echo "installed binary identity mismatch: ${installed_version_output}" >&2; exit 1 ;;
esac
installed_executable_digest="$(python3 -c "import hashlib,sys;print('sha256:'+hashlib.sha256(open(sys.argv[1],'rb').read()).hexdigest())" "$installed_bin")"

echo "isolated-install: comparing the actual resolved graph with the candidate rows"
CARGO_HOME="$install_home" cargo metadata --format-version 1 --offline \
    --manifest-path "${extracted_bin_pkg}/Cargo.toml" \
    > "${offline_root}/resolved-metadata.json"
python3 scripts/exact-candidate-isolated-install.py --mode compare \
    --metadata "${offline_root}/resolved-metadata.json" \
    --candidate-artifact "$CANDIDATE_ARTIFACT" \
    > "${offline_root}/graph-comparison.json"

echo "isolated-install: negative controls"
NEGATIVE_FAILURES=0

# Negative: missing selected .crate (registry copy without the crate file)
cp -r "$registry" "${work_parent}/registry-missing-crate"
control_registry="$(cargo_toml_path "${work_parent}/registry-missing-crate")"
missing_crate="$(find "${work_parent}/registry-missing-crate" -name "allow-core-${CANDIDATE_VERSION}.crate" -print -quit)"
test -f "$missing_crate"
rm -- "$missing_crate"
set +e
CARGO_HOME="$install_home" cargo metadata --format-version 1 --offline \
    --manifest-path "${extracted_bin_pkg}/Cargo.toml" \
    --config "source.crates-io.replace-with='candidate-local-registry'" \
    --config "source.candidate-local-registry.local-registry=$control_registry" \
    > /dev/null 2>&1
missing_crate_exit=$?
set -e
if [ "$missing_crate_exit" -eq 0 ]; then
    echo "negative missing-crate unexpectedly succeeded" >&2
    NEGATIVE_FAILURES=$((NEGATIVE_FAILURES + 1))
fi

# Negative: candidate checksum mutated
cp -r "$registry" "${work_parent}/registry-mutated"
control_registry="$(cargo_toml_path "${work_parent}/registry-mutated")"
mutated_crate="$(find "${work_parent}/registry-mutated" -name "allow-core-${CANDIDATE_VERSION}.crate" -print -quit)"
test -f "$mutated_crate"
printf 'x' >> "$mutated_crate"
set +e
CARGO_HOME="$install_home" cargo metadata --format-version 1 --offline \
    --manifest-path "${extracted_bin_pkg}/Cargo.toml" \
    --config "source.crates-io.replace-with='candidate-local-registry'" \
    --config "source.candidate-local-registry.local-registry=$control_registry" \
    > /dev/null 2>&1
mutated_exit=$?
set -e
if [ "$mutated_exit" -eq 0 ]; then
    echo "negative checksum-mutation unexpectedly succeeded" >&2
    NEGATIVE_FAILURES=$((NEGATIVE_FAILURES + 1))
fi

# Negative: mutate an exact consumed dependency, not an arbitrary (possibly
# unused root) index row. The helper retains both controls even on failure.
set +e
python3 scripts/exact-candidate-index-checksum.py \
    --registry "$registry" \
    --metadata "${offline_root}/resolved-metadata.json" \
    --consumed-rows "$consumed_rows" \
    --manifest "${extracted_bin_pkg}/Cargo.toml" \
    --work-dir "${work_parent}/index-checksum-control" \
    --output "${OUTPUT_DIR}/index-checksum-control-${GITHUB_RUN_ID:-local}-${GITHUB_RUN_ATTEMPT:-1}" \
    --repository-commit "$(git rev-parse HEAD)"
index_exit=$?
set -e
if [ "$index_exit" -ne 0 ]; then
    echo "negative index-checksum mismatch did not produce the expected checksum refusal" >&2
    NEGATIVE_FAILURES=$((NEGATIVE_FAILURES + 1))
fi

# Negative: offline external input incomplete
cp -r "$registry" "${work_parent}/registry-external"
control_registry="$(cargo_toml_path "${work_parent}/registry-external")"
first_external="$(find "${work_parent}/registry-external" -name "*.crate" ! -name "allow-*" ! -name "effortless-*" ! -name "cargo-allow-*" -print -quit)"
if [ -n "$first_external" ]; then
    rm -f "$first_external"
    set +e
    CARGO_HOME="$install_home" cargo metadata --format-version 1 --offline \
        --manifest-path "${extracted_bin_pkg}/Cargo.toml" \
        --config "source.crates-io.replace-with='candidate-local-registry'" \
        --config "source.candidate-local-registry.local-registry=$control_registry" \
        > /dev/null 2>&1
    external_exit=$?
    set -e
    if [ "$external_exit" -eq 0 ]; then
        echo "negative incomplete-external-input unexpectedly succeeded" >&2
        NEGATIVE_FAILURES=$((NEGATIVE_FAILURES + 1))
    fi
fi

# Negative: a stale ambient cargo-allow on PATH cannot satisfy the identity
# check (the installed binary is invoked by absolute path).
shadow_dir="${work_parent}/shadow-bin"
mkdir -p "$shadow_dir"
printf '#!/usr/bin/env bash\nexit 42\n' > "${shadow_dir}/cargo-allow"
chmod +x "${shadow_dir}/cargo-allow"
shadow_version="$(PATH="${shadow_dir}:${PATH}" "$installed_bin" --version || true)"
case "$shadow_version" in
    *"cargo-allow ${CANDIDATE_VERSION}"*) ;;
    *) echo "ambient shadow satisfied the identity check" >&2
       NEGATIVE_FAILURES=$((NEGATIVE_FAILURES + 1)) ;;
esac

# Characterized negatives (offline classification, no Cargo invocation):
# extra unselected package, wrong versions, compatible-but-unselected
# version, stale identity, receipt redaction.
python3 - "$CANDIDATE_ARTIFACT" <<'PY'
import copy
import json
import sys

sys.path.insert(0, "scripts")
import importlib.util

spec = importlib.util.spec_from_file_location(
    "isolated", "scripts/exact-candidate-isolated-install.py"
)
isolated = importlib.util.module_from_spec(spec)
spec.loader.exec_module(isolated)

artifact = json.loads(open(sys.argv[1], encoding="utf-8").read())
rows = artifact["rows"]

def metadata_with(overrides):
    packages = []
    for row in rows:
        entry = {
            "name": row["cargo_package_name"],
            "version": row["cargo_package_version"],
            "manifest_path": f"/checkout/target/package/{row['cargo_package_name']}-{row['cargo_package_version']}/Cargo.toml",
        }
        packages.append(overrides.get(entry["name"], entry))
    packages.extend(overrides.get("__extra__", []))
    return {"packages": packages, "workspace_members": []}

failures = []

# extra unselected intent package
meta = metadata_with({})
meta["packages"].append({"name": "intent-model", "version": "0.1.0", "manifest_path": "/x/Cargo.toml"})
comparison = isolated.compare_resolution(meta, rows)
if comparison["unexpected_packages"] != ["intent-model"]:
    failures.append("extra intent package not detected")

# wrong shared version and compatible-but-unselected internal version
meta = metadata_with({})
for package in meta["packages"]:
    if package["name"] == "effortless-repo-protocol":
        package["version"] = "0.1.1"
    if package["name"] == "allow-core":
        package["version"] = "0.2.0-rc.2"
comparison = isolated.compare_resolution(meta, rows)
if not comparison["version_mismatches"]:
    failures.append("version mismatch not detected")

# path source leak
meta = metadata_with({})
meta["packages"][0]["manifest_path"] = "/checkout/crates/allow-core/Cargo.toml"
comparison = isolated.compare_resolution(meta, rows)
if not comparison["path_sources"]:
    failures.append("workspace path source not detected")

# receipt classification: stale identity and redaction
payload = {
    "schema_id": "cargo-allow.isolated-install.v2",
    "schema_version": 2,
    "source_checkout_denied": True,
    "graph_comparison": {"expected_packages": 1, "matched_packages": 1},
    "cargo_lock_digest": "sha256:short",
}
if isolated.classify(payload) != "StaleInput":
    failures.append("stale identity not classified")
payload["cargo_lock_digest"] = "sha256:" + "a" * 64
payload["external_cache_identity"] = "/home/runner/work/private"
if isolated.classify(payload) != "PathLeakInReceipt":
    failures.append("private path not classified")
payload["external_cache_identity"] = "sha256:" + "b" * 64
payload["source_checkout_denied"] = False
if isolated.classify(payload) != "SourceFallbackDetected":
    failures.append("source fallback not classified")

if failures:
    for failure in failures:
        print(f"characterized negative failed: {failure}", file=sys.stderr)
    sys.exit(1)
print("characterized negatives: extra/sibling/version/path/stale/redaction/fallback all detected")
PY
if [ $? -ne 0 ]; then
    NEGATIVE_FAILURES=$((NEGATIVE_FAILURES + 1))
fi

if [ "$NEGATIVE_FAILURES" -ne 0 ]; then
    echo "${NEGATIVE_FAILURES} negative control(s) failed" >&2
    exit 1
fi

echo "isolated-install: assembling the typed receipt"
path_identity() {
    python3 -c 'import hashlib,sys;print("sha256:"+hashlib.sha256(sys.argv[1].encode()).hexdigest())' "$1"
}
install_root_identity="$(path_identity "$install_root")"
cargo_home_identity="$(path_identity "$install_home")"
cargo_lock_digest="$(python3 -c 'import hashlib,sys;print("sha256:"+hashlib.sha256(sys.stdin.buffer.read()).hexdigest())' < "$saved_lock")"
external_cache_identity="$cargo_lock_digest"
commit="$(git rev-parse HEAD)"
tree="$(git rev-parse HEAD^{tree})"
platform="$(rustc -vV | grep '^host:' | cut -d' ' -f2)"
toolchain="$(rustc -vV | grep 'release:' | cut -d' ' -f2)"

python3 scripts/exact-candidate-isolated-install.py --mode assemble \
    --candidate-artifact "$CANDIDATE_ARTIFACT" \
    --receipt-out "${OUTPUT_DIR}/isolated-install.receipt.json" \
    --params <(python3 - "$CANDIDATE_ARTIFACT" "${offline_root}/graph-comparison.json" \
        "$commit" "$tree" "$cargo_lock_digest" "$registry_index_digest" \
        "$external_cache_identity" "$install_root_identity" "$cargo_home_identity" \
        "$installed_executable_digest" "$installed_version_output" "$platform" "$toolchain" "$consumed_rows" <<'PY'
import json
import sys
from pathlib import Path

artifact = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
graph = json.loads(Path(sys.argv[2]).read_text(encoding="utf-8"))
params = {
    "candidate_rows": json.loads(
        Path(sys.argv[14]).read_text(
            encoding="utf-8"
        )
    ),
    "graph_comparison": graph,
    "repository_commit": sys.argv[3],
    "repository_tree": sys.argv[4],
    "cargo_lock_digest": sys.argv[5],
    "registry_index_digest": sys.argv[6],
    "external_cache_identity": sys.argv[7],
    "source_checkout_denied": True,
    "install_root_identity": sys.argv[8],
    "cargo_home_identity": sys.argv[9],
    "installed_executable_digest": sys.argv[10],
    "installed_version_output": sys.argv[11],
    "platform": sys.argv[12],
    "toolchain": sys.argv[13],
}
print(json.dumps(params, indent=2))
PY
)
classification="$(python3 scripts/exact-candidate-isolated-install.py --mode classify \
    --input-receipt "${OUTPUT_DIR}/isolated-install.receipt.json")"
if [ "$classification" != "Complete" ]; then
    echo "receipt classified ${classification}, expected Complete" >&2
    exit 1
fi
echo "isolated-install: receipt Complete at ${OUTPUT_DIR}/isolated-install.receipt.json"

# Durable copy of the exact installed binary for downstream consumers
# (#2926 qualification, release rehearsal); the harness work dirs are
# removed on cleanup.
mkdir -p "${OUTPUT_DIR}/install/bin"
cp "$installed_bin" "${OUTPUT_DIR}/install/bin/$(basename "$installed_bin")"
echo "isolated-install: durable binary at ${OUTPUT_DIR}/install/bin/$(basename "$installed_bin")"
