#!/usr/bin/env bash
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
site="${1:?Absolute R15-observed site}"
test $# -eq 3
python3 "$here/prepare.py" "$site"
exec bash "$here/../r48-deck-fallback/serve.sh" "$site" "$2" "$3" east
