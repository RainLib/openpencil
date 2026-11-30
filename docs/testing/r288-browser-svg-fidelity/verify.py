"""Replay the SVG capture on system WebKit and independently reopen the designs."""

import argparse
import functools
import http.server
import json
import os
from pathlib import Path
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
    ("symbol and use", "symbol", ["image"]),
    ("Mask and transform", "mask", ["image"]),
    ("External SVG img", "external", ["rectangle", "ellipse"]),
    ("Animated SVG", "animated", ["image"]),
    ("Inherited CSS fill", "cssfill", ["path"]),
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


def import_snapshot(binary, output, scope):
    seed = output / "blank.op"
    # MCP also writes its input design after a mutation. Reset for every scope.
    seed.write_text('{"version":"1.2","children":[]}', encoding="utf-8")
    design = output / f"{scope}.op"
    envelope = "\n".join([
        rpc(1, "import_web_snapshot", {"snapshotPath": str(output / f"{scope}.snapshot.json")}),
        rpc(2, "save_document", {"filePath": str(design)}),
        "",
    ])
    result = subprocess.run(
        [str(binary), "--mcp", str(seed)],
        input=envelope, text=True, capture_output=True, check=True, timeout=25,
        env=dict(os.environ, OPENPENCIL_DEV_PROFILE_DIR=str(output / "mcp-profile")),
    )
    responses = [json.loads(row) for row in result.stdout.splitlines()]
    receipts = [json.loads(row["result"]["content"][0]["text"]) for row in responses]
    assert len(receipts) == 2 and receipts[0]["wrote"] == receipts[1]["ok"] == "true", receipts
    root, = read(design)["children"]
    assert len({node["id"] for node in descendants(root)}) == int(receipts[0]["nodeCount"])
    frames = output / f"{scope}-skia"
    subprocess.run(
        [str(binary), "--render-shots", str(design), str(frames), "1", "--full-content"],
        check=True, stdout=subprocess.DEVNULL, timeout=30,
        env=dict(os.environ, OPENPENCIL_DEV_PROFILE_DIR=str(output / "cold-profile")),
    )
    return root, Image.open(frames / f"{root['id']}.png").convert("RGB"), receipts[0]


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
        if key in ("symbol", "mask", "animated"):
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
        result.append(entry)

    assert documents["picked"][0]["children"][0]["name"] == "SVG"
    picked, pixels, _ = documents["picked-strokeArt"]
    assert any(node.get("stroke") for node in descendants(picked) if node["type"] == "path")
    assert normalized(pixels).count((148, 23, 96)) > 500
    picked, pixels, _ = documents["picked-maskArt"]
    assert [node["type"] for node in picked["children"]] == ["image"]
    assert pixels.getpixel((58, 41)) == (255, 255, 255)
    assert pixels.getpixel((18, 41)) == (236, 77, 69)
    return {"scopes": SCOPES, "native_nodes": int(receipt["nodeCount"]), "samples": result}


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
    report = json.dumps(validate(output, documents), indent=2)
    (output / "receipt.json").write_text(report + "\n", encoding="utf-8")
    print(report)


if __name__ == "__main__":
    main()
