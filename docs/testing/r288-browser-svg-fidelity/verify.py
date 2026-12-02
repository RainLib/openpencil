"""Replay the SVG capture on system WebKit and independently reopen the designs."""

import argparse
import functools
import http.server
import json
import os
from pathlib import Path
import shutil
import subprocess
import threading

from PIL import Image


HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
SCOPES = ("full", "picked", "picked-strokeArt", "picked-maskArt")
ART = (
    ("Flat colors", "flat", ["rectangle", "ellipse"]),
    ("currentColor stroke", "stroke", ["path"]),
    ("Inline gradient", "gradient", ["rectangle"]),
    ("symbol and use", "symbol", ["group"]),
    ("Mask and transform", "mask", ["group"]),
    ("External SVG img", "external", ["rectangle", "ellipse"]),
    ("Animated SVG", "animated", ["image"]),
    ("Inherited CSS fill", "cssfill", ["path"]),
    ("Nested local reference", "localref", ["group", "group", "path"]),
    ("Object box clip", "clip", ["group"]),
    ("Alpha mask and region", "alpha", ["group"]),
    ("Stylesheet paint", "styledref", ["image"]),
    ("Linked SVG sprite", "sprite", ["ellipse", "group", "group"]),
)


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def descendants(node):
    yield node
    for child in node.get("children", []):
        yield from descendants(child)


def rpc(identifier, name, args):
    return json.dumps({
        "jsonrpc": "2.0",
        "id": identifier,
        "method": "tools/call",
        "params": {"name": name, "arguments": args},
    })


def run_mcp(binary, output, seed, calls):
    result = subprocess.run(
        [str(binary), "--mcp", str(seed)],
        input="\n".join([*calls, ""]), text=True, capture_output=True, check=True, timeout=25,
        env=dict(os.environ, OPENPENCIL_DEV_PROFILE_DIR=str(output / "mcp-profile")),
    )
    responses = [json.loads(row) for row in result.stdout.splitlines()]
    assert len(responses) == len(calls), responses
    assert all("error" not in row and not row["result"].get("isError") for row in responses), responses
    return [json.loads(row["result"]["content"][0]["text"]) for row in responses]


def reopen(binary, output, design):
    root, = read(design)["children"]
    frames = output / f"{design.stem}-skia"
    subprocess.run(
        [str(binary), "--render-shots", str(design), str(frames), "1", "--full-content"],
        check=True, stdout=subprocess.DEVNULL, timeout=30,
        env=dict(os.environ, OPENPENCIL_DEV_PROFILE_DIR=str(output / "cold-profile")),
    )
    return root, Image.open(frames / f"{root['id']}.png").convert("RGB")


def import_snapshot(binary, output, scope):
    seed = output / "blank.op"
    # MCP also writes its input design after a mutation. Reset for every scope.
    seed.write_text('{"version":"1.2","children":[]}', encoding="utf-8")
    design = output / f"{scope}.op"
    imported, saved = run_mcp(binary, output, seed, [
        rpc(1, "import_web_snapshot", {"snapshotPath": str(output / f"{scope}.snapshot.json")}),
        rpc(2, "save_document", {"filePath": str(design)}),
    ])
    assert imported["wrote"] == saved["ok"] == "true", (imported, saved)
    root, pixels = reopen(binary, output, design)
    assert len({node["id"] for node in descendants(root)}) == int(imported["nodeCount"])
    return root, pixels, imported


def normalized(rgb_crop):
    return (rgb_crop.get_flattened_data() if hasattr(rgb_crop, "get_flattened_data")
            else list(rgb_crop.getdata()))


def validate(output, documents):
    full, design, receipt = documents["full"]
    assert receipt["warnings"] == "some SVG artwork was imported as a raster capture", receipt
    assert any(
        node.get("content") == "Live witness updated at runtime" for node in descendants(full)
    )
    main = next(node for node in full["children"] if node["name"] == "main")
    web = read(output / "webkit.json")
    viewport = read(output / "full.snapshot.json")["viewport"]
    browser = Image.open(output / "browser.png").convert("RGB").resize(
        (viewport["width"], viewport["height"]), Image.Resampling.BOX
    )
    result = []
    for title, key, expected in ART:
        card = next(
            card for card in main["children"]
            if any(node.get("content") == title for node in descendants(card))
        )
        art = next(node for node in card["children"] if node["name"] != "p")
        actual = sorted(child["type"] for child in art.get("children", [])) or [art["type"]]
        assert sorted(expected) == actual, (key, actual)
        assert art["width"] == 116 and art["height"] == 82
        x, y = int(web[key]["box"]["x"]), int(web[key]["box"]["y"])
        area = (x, y, x + 116, y + 82)
        old, new = normalized(browser.crop(area)), normalized(design.crop(area))
        max_rgb_error = [
            max(abs(a - b) for a, b in zip(source, rendered))
            for source, rendered in zip(old, new)
        ]
        average = round(sum(max_rgb_error) / len(max_rgb_error), 3)
        entry = {"sample": key, "types_after_reopen": actual}
        if key != "animated":
            assert average < 2, (key, average)
            entry["mean_max_rgb_error_0_to_255"] = average
        if key in ("animated", "styledref"):
            assert art["name"] == "SVG (raster capture)"
            entry["pixel_crop"] = normalized(
                Image.open(output / f"crop-{x}-{y}.png").convert("RGB")
            ) == new
            assert entry["pixel_crop"], key
        if key == "animated":
            assert web["runningAnimation"] and new.count((20, 115, 76)) > 200
            entry["animation_preserved_as"] = "one static WebKit frame"
        if key == "stroke":
            path, = art["children"]
            assert path["stroke"]["thickness"] == 7
        if key == "gradient":
            filled, = art["children"]
            assert filled["fill"][0]["type"] == "linear_gradient"
            assert len(filled["fill"][0]["stops"]) == 2
        if key == "symbol":
            assert sum(node["type"] == "path" for node in descendants(art)) == 1
            assert any(node.get("maskType") == "alpha" for node in descendants(art))
        if key == "mask":
            assert any(node.get("maskType") == "luminance" for node in descendants(art))
            assert any(node["type"] == "ellipse" for node in descendants(art))
        if key == "localref":
            paths = [node for node in descendants(art) if node["type"] == "path"]
            assert len(paths) == 3
            assert any(path["fill"][0]["type"] == "linear_gradient" for path in paths)
            assert [round(path["stroke"]["thickness"], 2) for path in paths if path.get("stroke")] == [2.7, 2.5]
            assert design.getpixel((x + 30, y + 30)) == (43, 101, 176)
            assert design.getpixel((x + 72, y + 45)) == (179, 45, 101)
        if key == "clip":
            assert any(node.get("fillRule") == "evenodd" for node in descendants(art))
            assert design.getpixel((x + 58, y + 41)) == (255, 255, 255)
            assert design.getpixel((x + 27, y + 41)) == (54, 131, 160)
        if key == "alpha":
            assert sum(node.get("maskType") == "alpha" for node in descendants(art)) == 2
            assert design.getpixel((x + 18, y + 43)) == (255, 255, 255)
            actual = design.getpixel((x + 31, y + 43))
            assert max(abs(a - b) for a, b in zip(actual, (140, 172, 210))) <= 2, actual
        if key == "sprite":
            assert sum(node["type"] == "path" for node in descendants(art)) == 2
            assert not any(node["type"] == "image" for node in descendants(art))
            assert design.getpixel((x + 16, y + 30)) == (166, 113, 206)
            assert design.getpixel((x + 85, y + 48)) == (35, 124, 177)
            assert design.getpixel((x + 54, y + 32)) == (50, 138, 84)
        if key == "external":
            assert art["name"] == "img"
        result.append(entry)

    assert documents["picked"][0]["children"][0]["name"] == "svg"
    picked, pixels, _ = documents["picked-strokeArt"]
    assert any(node.get("stroke") for node in descendants(picked) if node["type"] == "path")
    assert normalized(pixels).count((148, 23, 96)) > 500
    picked, pixels, _ = documents["picked-maskArt"]
    svg, = picked["children"]
    assert svg["name"] == "svg" and [node["type"] for node in svg["children"]] == ["group"]
    assert any(node.get("maskType") == "luminance" for node in descendants(svg))
    assert pixels.getpixel((58, 41)) == (237, 242, 247)
    assert pixels.getpixel((18, 41)) == (236, 77, 69)
    return {"scopes": SCOPES, "native_nodes": int(receipt["nodeCount"]), "samples": result}


def verify_edits(binary, output, root):
    blue, = (node for node in descendants(root) if node["type"] == "path"
             and any(fill.get("color") == "#2b65b0" for fill in node.get("fill", [])))
    mask, = (node for node in descendants(root) if node.get("maskType") == "luminance")
    hole, = (node for node in descendants(mask) if node["type"] == "ellipse")
    seed, edited = output / "edit-seed.op", output / "edited.op"
    shutil.copyfile(output / "full.op", seed)

    def operation(node, patch):
        return f'U({json.dumps(node["id"])}, {json.dumps(patch)})'

    new_color = "#14734c"
    _, _, saved = run_mcp(binary, output, seed, [
        rpc(1, "batch_design", {"operations": operation(
            blue, {"fill": [{"type": "solid", "color": new_color}]}
        )}),
        rpc(2, "batch_design", {"operations": operation(hole, {"x": hole["x"] + 35})}),
        rpc(3, "save_document", {"filePath": str(edited)}),
    ])
    assert saved["ok"] == "true"
    cold, pixels = reopen(binary, output, edited)
    by_id = {node["id"]: node for node in descendants(cold)}
    assert by_id[hole["id"]]["x"] == hole["x"] + 35
    assert by_id[blue["id"]]["fill"][0]["color"] == new_color
    web = read(output / "webkit.json")

    def pixel(key, dx, dy):
        b = web[key]["box"]
        return pixels.getpixel((int(b["x"]) + dx, int(b["y"]) + dy))

    assert pixel("localref", 30, 30) == (20, 115, 76)
    assert pixel("localref", 72, 45) == (179, 45, 101)
    assert pixel("mask", 58, 41) == (236, 77, 69)
    assert pixel("mask", 96, 41) == (255, 255, 255)
    return {"recolored_one_instance": True, "moved_only_mask_hole": True}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--binary", type=Path, default=REPO / "target/debug/openpencil-desktop")
    args = parser.parse_args()
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=HERE)
    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        subprocess.run(
            ["swift", str(HERE / "verify.swift"), f"http://127.0.0.1:{server.server_port}/page.html",
             str(output)],
            cwd=REPO, check=True, timeout=40,
        )
    documents = {scope: import_snapshot(args.binary.resolve(), output, scope) for scope in SCOPES}
    evidence = validate(output, documents)
    evidence["edits_after_reopen"] = verify_edits(args.binary.resolve(), output, documents["full"][0])
    report = json.dumps(evidence, indent=2)
    (output / "receipt.json").write_text(report + "\n", encoding="utf-8")
    print(report)


if __name__ == "__main__":
    main()
