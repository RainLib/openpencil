#!/usr/bin/env python3
"""Stage the browser editor's exact static strings without embedding them in Wasm."""

import json
from pathlib import Path
import sys


def stage(out):
    root = Path(__file__).resolve().parents[1]
    codegen = root / "crates/op-codegen/src"
    read = lambda path: path.read_bytes().decode("utf-8")
    assets = {
        "shadcnKitJson": read(root / "crates/op-editor-core/assets/shadcn-kit.json"),
        "htmlPrototypeRuntime": read(codegen / "html_prototype/expression.js")
        + read(codegen / "codegen_html_prototype.js"),
    }
    # The functions return text only. In particular, the exported HTML
    # runtime is not evaluated in the editor, and remains inline in its file.
    out.write_text(
        "// Generated from the native editor sources.\n"
        + "".join(f"export function {key}() {{ return {json.dumps(value)}; }}\n"
                  for key, value in assets.items()),
        encoding="utf-8",
    )


if __name__ == "__main__":
    stage(Path(sys.argv[1]))
