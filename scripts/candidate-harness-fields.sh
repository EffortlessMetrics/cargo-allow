#!/usr/bin/env bash
# Decode an allocation returned by candidate-harness-owned-dir.py. NUL is
# unambiguous even for tab/newline paths. Binary output bypasses Windows
# newline translation. Set no destination until every field has arrived.
read_owned_fields() {
  local record=$1 owned_path owned_token owned_head
  [[ $# -eq 3 || $# -eq 4 ]] || return 1
  {
    IFS= read -r -d '' owned_path || return 1
    IFS= read -r -d '' owned_token || return 1
    if [[ $# -eq 4 ]]; then
      IFS= read -r -d '' owned_head || return 1
    fi
  } < <(
    printf '%s' "${record}" | python3 -c 'import json, sys
allocation = json.load(sys.stdin)
keys = ("path", "token", "git_head") if sys.argv[1] == "4" else ("path", "token")
fields = [allocation[key] for key in keys]
if not all(isinstance(value, str) and value and "\0" not in value for value in fields):
    raise SystemExit("invalid candidate directory identity")
sys.stdout.buffer.write(("\0".join(fields) + "\0").encode("utf-8"))' "$#"
  )
  printf -v "$2" '%s' "${owned_path}"
  printf -v "$3" '%s' "${owned_token}"
  if [[ $# -eq 4 ]]; then
    printf -v "$4" '%s' "${owned_head}"
  fi
}

# Escape a native path as one TOML basic string. Keep literal Unicode.
# JSON's default surrogate pairs are invalid in TOML. A backslash is a
# separator on Windows but part of a filename on Unix.
cargo_toml_path() {
  python3 -c 'import json, sys
from pathlib import Path
path = Path(sys.argv[1]).as_posix()
literal = json.dumps(path, ensure_ascii=False).replace("\x7f", "\\u007f")
sys.stdout.buffer.write((literal + "\n").encode("utf-8"))' "$1"
}
