#!/usr/bin/env bash
# Exact-candidate qualification stage (#2926): run the complete supported
# first-hour/lifecycle journey from the isolated installed binary produced by
# #2925, validate every machine artifact, and emit the typed
# cargo-allow.exact-candidate.v2 receipt.
#
# Consumes without recomputing semantic identity:
#   - the #2924 candidate artifact (target/exact-candidate-package-candidate/)
#   - the #2925 isolated-install receipt and executable in ISOLATED_INSTALL_DIR
#     (defaults to target/exact-candidate-isolated-install/)
#
# No tag, upload, publication, or live registry change occurs.

set -euo pipefail

ROOT="$(git rev-parse --show-toplevel)"
cd "$ROOT"
exec python3 -B scripts/exact-candidate-qualification.py
