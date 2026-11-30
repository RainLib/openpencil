#!/usr/bin/env python3
"""Stage the browser editor's exact static strings without embedding them in Wasm."""

from base64 import b64encode
import json
from pathlib import Path
from runpy import run_path
from struct import pack
import sys


def english_fallback(root):
    # Use the same canonical Rust shards as the lazy locales. The layout
    # matches op-i18n's packed lookup, with both lengths in a single asset.
    exporter = run_path(str(root / "tools/export-i18n-catalogs.py"))
    entries = sorted(exporter["load_catalogs"]()["en"].items())
    index, keys, values = bytearray(), bytearray(), bytearray()
    for ordinal, (key, value) in enumerate(entries):
        if not key or "\0" in key or "\0" in value:
            raise ValueError(f"invalid packed English entry: {key!r}")
        if ordinal % 16 == 0:
            index.extend(pack("<II", len(keys), len(values)))
        keys.extend(key.encode("utf-8") + b"\0")
        values.extend(value.encode("utf-8") + b"\0")
    header = pack("<II", len(index), len(keys)) + index
    text = keys + values
    return b64encode(header).decode("ascii"), text.decode("utf-8"), len(header) + len(text)


def stage(out):
    root = Path(__file__).resolve().parents[1]
    codegen = root / "crates/op-codegen/src"
    motion = root / "crates/op-pen-loader/src/shader_motion"
    read = lambda path: path.read_bytes().decode("utf-8")
    sdf = root / "crates/op-editor-ui/src/pen_sdf"
    core = root / "crates/op-editor-core/src"
    coordinates = read(sdf / "coordinates.sksl")
    canvas_kit_shaders = {
        name: (coordinates if name in ("seed", "jump", "distance") else "")
        + read(sdf / f"{name}.sksl")
        for name in ("analytic", "seed", "jump", "distance", "gaussian", "scharr")
    }
    canvas_kit_shaders.update({
        name: read(core / f"{name}.sksl")
        for name in ("adaptive_contrast", "linear_burn", "ordered_shadow_blend")
    })
    assets = {
        "shadcnKitJson": read(root / "crates/op-editor-core/assets/shadcn-kit.json"),
        "htmlPrototypeRuntime": read(codegen / "html_prototype/expression.js")
        + read(codegen / "codegen_html_prototype.js"),
    }
    programs = [read(motion / f"{name}.sksl")
                for name in ("candlesticks", "spark_burst", "iridescent_glass")]
    header, text, byte_length = english_fallback(root)
    # Keep the exported HTML runtime as text. It is not evaluated in the
    # editor, and remains inline in its file.
    out.write_text(
        "// Generated from the native editor sources.\n"
        + "".join(f"export function {key}() {{ return {json.dumps(value)}; }}\n"
                  for key, value in assets.items())
        + f"const motionPrograms = {json.dumps(programs)};\n"
        + "export function motionPresetSource(index) { return motionPrograms[index]; }\n"
        + f"const canvasKitShaders = {json.dumps(canvas_kit_shaders)};\n"
        + "export function canvasKitShaderSource(name) { return canvasKitShaders[name]; }\n"
        + "export function englishFallbackV1() {\n"
        + f"  const header = atob({json.dumps(header)});\n"
        + f"  const bytes = new Uint8Array({byte_length});\n"
        + "  for (let i = 0; i < header.length; i++) bytes[i] = header.charCodeAt(i);\n"
        + f"  bytes.set(new TextEncoder().encode({json.dumps(text)}), header.length);\n"
        + "  return bytes;\n"
        + "}\n",
        encoding="utf-8",
    )


if __name__ == "__main__":
    stage(Path(sys.argv[1]))
