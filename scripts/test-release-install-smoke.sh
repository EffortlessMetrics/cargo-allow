#!/usr/bin/env bash
# Characterization checks for scripts/release-install-smoke.sh.
# With no arguments, installs the pinned published version from crates.io.
# Use --offline to run only the local install-root controls.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT}"

if [[ $# == 0 ]]; then
  published_version="0.1.10"
  install_root="${ROOT}/target/release-install-smoke-test"

  rm -rf "${install_root}"
  mkdir -p "${install_root}"

  INSTALL_ROOT="${install_root}" bash scripts/release-install-smoke.sh "${published_version}"

  printf 'ok release-install-smoke characterization for %s\n' "${published_version}"
  exit 0
fi
[[ $# == 1 && $1 == --offline ]] || { echo "usage: $0 [--offline]" >&2; exit 2; }

scratch="$(mktemp -d)"
trap 'rm -rf -- "${scratch}"' EXIT
scratch="$(cd -- "${scratch}" && pwd -P)"
export TMPDIR="${scratch}/temporary parent"
export TRACE="${scratch}/trace"
export PATH="${scratch}/tools:${PATH}"
mkdir -p "${scratch}/tools" "${TMPDIR}"

cat > "${scratch}/tools/cargo" <<'CARGO'
#!/usr/bin/env bash
set -euo pipefail
[[ $# == 7 && $1 == install && $2 == cargo-allow && $3 == --version &&
   $4 == 0.2.0 && $5 == --locked && $6 == --root ]]
root="$7"
suffix=""
case "$(uname -s)" in
  MINGW*|MSYS*|CYGWIN*) root="$(cygpath -u "${root}")"; suffix=".exe" ;;
esac
[[ -d "${root}" && ! -e "${root}/bin" ]]
printf '%s\n' "${root}" > "${TRACE}.root"
if [[ "${MODE}" == missing ]]; then exit 0; fi
mkdir "${root}/bin"
cat > "${root}/bin/cargo-allow${suffix}" <<'BIN'
#!/usr/bin/env bash
set -eu
printf '%s\n' "$*" >> "${TRACE}.calls"
if [[ "$1" == --version ]]; then echo "cargo-allow ${REPORTED}"; fi
BIN
chmod +x "${root}/bin/cargo-allow${suffix}"
CARGO

cat > "${scratch}/tools/cargo-allow" <<'AMBIENT'
#!/usr/bin/env bash
touch "${TRACE}.ambient"
echo 'cargo-allow 0.2.0'
AMBIENT
chmod +x "${scratch}/tools/"*
unset INSTALL_ROOT
modes=(normal missing wrong)
if ln -s "${TMPDIR}" "${scratch}/alias" && [[ -L "${scratch}/alias" ]]; then
  modes+=(alias)
fi
for mode in "${modes[@]}"; do
  export MODE="${mode}" REPORTED=0.2.0
  if [[ "${mode}" == normal || "${mode}" == alias ]]; then
    if [[ "${mode}" == alias ]]; then
      unset INSTALL_ROOT
      TMPDIR="${scratch}/alias"
    fi
    bash scripts/release-install-smoke.sh 0.2.0
    diff -u - "${TRACE}.calls" <<'CALLS'
--version
doctor
check --help
doctor --profile spec-system --help
CALLS
  else
    export INSTALL_ROOT="${scratch}/shared parent"
    mkdir -p "${INSTALL_ROOT}/bin"
    cp "${scratch}/tools/cargo-allow" "${INSTALL_ROOT}/bin/"
    if [[ "${mode}" == wrong ]]; then REPORTED=0.2.1; fi
    if bash scripts/release-install-smoke.sh 0.2.0 > "${TRACE}.log" 2>&1; then
      echo "expected rejection for ${mode}" >&2
      exit 1
    fi
    if [[ "${mode}" == missing ]]; then
      grep -F 'expected installed executable' "${TRACE}.log"
      [[ ! -e "${TRACE}.calls" ]]
    else
      grep -F 'reported cargo-allow 0.2.1, expected cargo-allow 0.2.0' "${TRACE}.log"
      [[ "$(cat "${TRACE}.calls")" == --version ]]
    fi
    [[ -f "${INSTALL_ROOT}/bin/cargo-allow" ]]
  fi
  IFS= read -r installed_root < "${TRACE}.root"
  parent="$(cd -- "${INSTALL_ROOT:-${TMPDIR}}" && pwd -P)"
  [[ "${installed_root}" == "${parent}"/release-install-smoke.* ]]
  [[ ! -e "${installed_root}" && ! -e "${TRACE}.ambient" ]]
  rm -f "${TRACE}.root" "${TRACE}.calls"
done
echo "release install smoke offline controls passed"
