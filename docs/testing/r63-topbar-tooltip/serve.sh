#!/usr/bin/env bash
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
test $# -eq 3
python3 "$here/prepare.py" "$1"
exec bash "$here/../r48-deck-fallback/serve.sh" "$1" "$2" "$3" east
