#!/usr/bin/env python3
"""Add the R58 *test* observer to an already R15-observed release site."""
from pathlib import Path
import shutil
import sys

site = Path(sys.argv[1])
pkg = site / "pkg"
here = Path(__file__).resolve().parent
for leaf, stage in {
    "r15-probe.js": "r32-r15-probe.js",
    "browser-probes.mjs": "r27-browser-probes.mjs",
    "r15-manifest.json": "r32-probe-manifest.json",
    "r15-symbols.json": "r58-symbols.json",
    "build-manifest.json": "r48-build.json",
}.items():
    shutil.copyfile(site / leaf, pkg / stage)
shutil.copyfile(here / "probe.js", pkg / "r58-probe.js")
page = (site / "index.html").read_text().replace(
    'src="/r15-probe.js"', 'src="/pkg/r32-r15-probe.js"'
)
(site / "r32-index.html").write_text(page)
needle = '<script type="module" src="/browser-probes.mjs"></script>'
assert page.count(needle) == 1
(pkg / "r58.html").write_text(page.replace(
    needle,
    '<script src="/pkg/r58-probe.js"></script>\n'
    '<script type="module" src="/pkg/r27-browser-probes.mjs"></script>',
))

bridge, = (pkg / "snippets").glob("*/src/op_ck_bridge.js")
source = bridge.read_text()
old = "return globalThis.r15?.observeBridge(observed) ?? observed;"
new = ("const instrumented = globalThis.r15?.observeBridge(observed) ?? observed;\n"
       "  return globalThis.r58?.observeBridge(instrumented) ?? instrumented;")
if new not in source:
    assert source.count(old) == 1
    bridge.write_text(source.replace(old, new))
