#!/usr/bin/env python3
"""Diagnostic only: skip Play's blur in a disposable pre-follow-up stage."""
import sys
from pathlib import Path

site = Path(sys.argv[1]).resolve()
assert not site.is_relative_to(Path(__file__).resolve().parents[3])
assert (site / "pkg/r63.html").is_file(), "prepare the disposable copy first"
bridge, = (site / "pkg/snippets").glob("*/src/op_ck_bridge.js")
source = bridge.read_text()
anchor = "    fillDropShadow(x, y, w, h, radius, blur, r, g, b, a) {\n"
clause = "      if (y >= 47 && y < 51 && h > 25 && h <= 28 && w > 100 && blur <= 5) return;\n"
assert source.count(anchor) == 1 and clause not in source
bridge.write_text(source.replace(anchor, anchor + clause))
