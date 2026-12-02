#!/usr/bin/env python3
"""Build a tiny, original WOFF2 from the R279 synthetic glyphs, not a system font."""

import io
import sys
from pathlib import Path

from fontTools.designspaceLib import AxisDescriptor, DesignSpaceDocument, SourceDescriptor
from fontTools.ttLib import TTFont
from fontTools.varLib import build

root = Path(__file__).resolve().parent
sys.path.insert(0, str(root.parent / "r279-browser-fonts"))
from make_fonts import sfnt, tables

document = DesignSpaceDocument()
document.addAxis(AxisDescriptor(name="Weight", tag="wght", minimum=400, default=400, maximum=700))
for weight in (400, 700):
    master = TTFont(io.BytesIO(sfnt(tables("OP R300 Variable", weight))), recalcTimestamp=False)
    master["head"].created = master["head"].modified = 3660681600
    document.addSource(SourceDescriptor(name=str(weight), font=master, location={"Weight": weight}))
font, _, _ = build(document, exclude=["MVAR"])
font.recalcTimestamp = False
font.flavor = "woff2"
font.save(root / "variable.woff2")
