#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/../.."
if [[ "$(uname -s)" != Darwin ]]; then
  echo "This AppKit/WebKit probe needs macOS. Production Browser slots remain static." >&2
  exit 1
fi
lab_dir="${1:-$PWD/target/r13-browser-host}"
mkdir -p "$lab_dir"
lab_dir="$(cd "$lab_dir" && pwd)"

xcrun swiftc -swift-version 5 -warnings-as-errors -emit-library -module-name OpR13BrowserDock \
  -framework AppKit -framework WebKit tools/r13-browser-host/{Policy,BrowserDock}.swift \
  -o "$lab_dir/libOpR13BrowserDock.dylib"
xcrun swiftc -swift-version 5 -warnings-as-errors -framework WebKit \
  tools/r13-browser-host/{Policy,PolicyCheck}.swift -o "$lab_dir/policy-check"
"$lab_dir/policy-check"
cargo build --locked --offline -p op-host-desktop --example r13-browser-host
echo "Build and non-window policy checks complete. Run the example explicitly to open a window."
