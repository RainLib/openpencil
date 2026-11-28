#!/usr/bin/env python3
"""Add a local screenshot/trace observer without changing a release Wasm."""
from pathlib import Path
import shutil
import subprocess
import sys

here = Path(__file__).resolve().parent
site = Path(sys.argv[1])
pkg = site / "pkg"
bridge, = (pkg / "snippets").glob("*/src/op_ck_bridge.js")
if "globalThis.r63?.observeBridge(hover)" not in bridge.read_text():
    subprocess.run(
        [sys.executable, here / "../r58-topbar-hover/prepare.py", site], check=True
    )
shutil.copyfile(here / "product-probe.js", pkg / "r63-probe.js")
page = (pkg / "r58.html").read_text()
needle = '<script src="/pkg/r58-probe.js"></script>'
assert page.count(needle) == 1
(pkg / "r63.html").write_text(
    page.replace(needle, needle + '\n<script src="/pkg/r63-probe.js"></script>')
)
source = bridge.read_text()
old = "return globalThis.r58?.observeBridge(instrumented) ?? instrumented;"
new = ("const hover = globalThis.r58?.observeBridge(instrumented) ?? instrumented;\n"
       "  return globalThis.r63?.observeBridge(hover) ?? hover;")
if new not in source:
    assert source.count(old) == 1
    bridge.write_text(source.replace(old, new))
