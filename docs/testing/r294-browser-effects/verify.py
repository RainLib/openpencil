"""Check native capture payloads and reopened designs from independent renderers."""

import argparse
import json
from pathlib import Path

from PIL import Image, ImageDraw


def wire(directory, name="initial.wire"):
    return [json.loads(part) for part in (directory / name).read_text().split("\n", 1)]


def tree(node, depth=0):
    yield node, depth
    for child in node.get("children", []):
        yield from tree(child, depth + 1)


def nodes(node):
    return (node for node, _ in tree(node))


def native(directory):
    root, = json.loads((directory / "rainlib.op").read_text())["children"]
    png = Image.open(directory / "skia" / (root["id"] + ".png")).convert("RGB")
    return root, png


def structure(directory):
    _, whole = wire(directory)
    _, picked = wire(directory, "picked.wire")
    assert whole["title"] == "127.0.0.1" and "source" not in whole
    root = whole["root"]
    assert root["tag"] == "div" and root["rect"]["h"] == 1300
    assert [node["tag"] for node in root["children"]] == ["nav", "main", "footer"]
    nav = root["children"][0]
    assert nav["rect"]["y"] == 0 and nav["styles"]["position"] == "sticky"
    # The explicit DOM ID keeps the first wrapper, but its anonymous
    # equal-size child collapses. Other visual boundaries stay separate.
    assert [node["tag"] for node in nav["children"]] == ["div"] * 5
    assert [node["tag"] for node in nav["children"][0]["children"]] == ["button"]
    main = root["children"][1]
    assert [node["rect"]["w"] for node in main["children"] if node["tag"] == "div"] == [70, 59]
    assert sum("filter" in node.get("styles", {}) for node in main["children"]) == 2
    assert picked["title"] == "Picked subtree keeps its title"
    assert picked["root"]["rect"]["y"] == 142
    assert picked["root"]["rect"]["h"] == 40
    assert [node["tag"] for node in picked["root"]["children"]] == ["button"]
    assert [node["text"] for node in nodes(picked["root"]) if "text" in node] == ["Equal box"]
    return {"semantic_root_survives": True, "remaining_wrapper_guards": 4,
            "selected_scope_y": 142, "whole_page_header_y": 0}


def fixture_blur(directory):
    root, png = native(directory)
    back = next(n for n in nodes(root) if any(e["type"] == "background_blur"
                                             for e in n.get("effects", [])))
    blur = next(n for n in nodes(root) if any(e["type"] == "blur" for e in n.get("effects", [])))
    assert back["effects"] == [{"type": "background_blur", "radius": 16}]
    assert blur["effects"] == [{"type": "blur", "radius": 6}]
    assert {n["type"] for n in nodes(back)} == {"ellipse", "frame", "path"}
    assert png.size == (480, 848)
    alpha = next(n for n in nodes(root) if n["type"] == "group" and n.get("name") == "svg")
    assert alpha["effects"][0]["type"] == "shadow" and alpha["effects"][0]["blur"] == 8
    assert any(n["type"] == "path" for n in nodes(alpha))
    assert png.getpixel((344, 350)) == (255, 255, 255)
    assert max(png.getpixel((381, 352))) < 245
    line = [png.getpixel((x, 95))[0] for x in range(220, 264, 4)]
    assert line == sorted(line) and 115 <= line[5] <= 145 and line[-1] - line[0] > 225
    result = {"editable_search_sigma_px": 8, "editable_layer_sigma_px": 3,
              "svg_shadow_uses_alpha": True, "native_search_edge_r": line}
    chromium = directory / "chromium.png"
    if chromium.exists():
        reference = Image.open(chromium).convert("RGB")
        assert reference.size == png.size
        browser_line = [reference.getpixel((x, 95))[0] for x in range(220, 264, 4)]
        maximum = max(abs(a - b) for a, b in zip(line, browser_line))
        assert maximum <= 3, (line, browser_line)
        result.update({"chromium_search_edge_r": browser_line, "max_sample_delta": maximum})
    return result


def rainlib(directory):
    manifest, initial = wire(directory)
    root = initial["root"]
    assert initial["title"] == "blog.rainlib.com" and "source" not in initial
    assert root["tag"] == "div" and root["rect"]["w"] == 480 and root["rect"]["h"] > 3500
    assert {"nav", "main", "footer"} <= {n["tag"] for n in root["children"]}
    assert sum("backdropCapture" in n for n in nodes(root)) == 1
    nav = next(n for n in root["children"] if n["tag"] == "nav")
    search = next(n for n in nodes(nav) if n.get("tag") == "button"
                  and n.get("styles", {}).get("backdrop-filter") == "blur(8px)")
    assert nav["rect"]["y"] == 0 and search["rect"]["y"] == 13
    bounds = json.loads((directory / "backdrop-1.plan.json").read_text())
    assert bounds[:2] == [480, 680]
    tiles = ((bounds[0] + bounds[2] - 1) // bounds[2]
             * ((bounds[1] + bounds[3] - 1) // bounds[3]))
    assert tiles == (2 if directory.name == "short-final" else 1)

    frame, png = native(directory)
    assert frame["name"] == "blog.rainlib.com"
    assert png.size == (480, round(root["rect"]["h"]))
    assert {"main", "nav", "footer"} <= {n["name"] for n in frame["children"]}
    assert any(n.get("name") == "Web backdrop (snapshot)" and n["type"] == "image" for n in nodes(frame))
    button = next(n for n in nodes(frame) if n.get("name") == "button"
                  and [e for e in n.get("effects", []) if e["type"] == "background_blur"
                       and e["radius"] == 16] and n["width"] == 34)
    assert any(n["type"] == "path" for n in nodes(button))
    assert any(n.get("name") == "RainLib" and n["type"] == "text" for n in nodes(frame))
    assert any(n.get("name") == "img" and n["type"] == "frame"
               and any(c["type"] == "path" for c in nodes(n)) for n in nodes(frame))
    assert any(n.get("name") == "img" and n["type"] == "group"
               and any(e["type"] == "shadow" for e in n.get("effects", [])) for n in nodes(frame))
    points = [png.getpixel(pt) for pt in ((32, 171), (405, 172), (32, 695))]
    assert min(channel for rgb in points for channel in rgb) >= 125, points
    return {"layers": len(list(nodes(root))), "max_depth": max(d for n, d in tree(root)),
            "navigation_depth": max(d for n, d in tree(nav)), "full_page_height": png.height,
            "tiles": tiles, "hero_rgb_samples": points,
            "font_assets": len(manifest.get("assets", [])),
            "fonts_incomplete": manifest.get("incomplete", False)}


def comparison(directory):
    witness = directory / "short-final"
    before = Image.open(witness / "browser.png").convert("RGB").resize((480, 620), Image.Resampling.BOX)
    _, after = native(witness)
    # The hidden WebKit screenshot does not rasterize the sticky glass nav.
    # Compare the hero at identical source coordinates without that strip.
    hero = (0, 61, 480, 620)
    result = Image.new("RGB", (1000, 611), "#15171d")
    draw = ImageDraw.Draw(result)
    draw.text((12, 13), "LIVE BROWSER / ANIMATED FRAME", fill="#dbdfed")
    draw.text((508, 13), "OPENPENCIL / REOPENED EDITABLE DESIGN", fill="#dbdfed")
    result.paste(before.crop(hero), (12, 40))
    result.paste(after.crop(hero), (508, 40))
    result.save(directory / "rainlib-comparison.png")
    fallback = witness / "before-export-fonts.png"
    if fallback.exists():
        def headline_ink(image):
            return sum(max(image.getpixel((x, y))) < 85
                       for x in range(135, 345) for y in range(277, 340))

        before_count = headline_ink(Image.open(fallback).convert("RGB"))
        actual, live = headline_ink(after), headline_ink(before)
        assert abs(actual - live) < abs(before_count - live)
        return {"old_native_without_document_face": before_count,
                "new_native_with_document_face": actual, "live_browser": live}
    return None


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    directory = parser.parse_args().directory
    receipt = {
        "structure_fixture": structure(directory / "structure"),
        "search_blur_fixture": fixture_blur(directory / "blur"),
        "short_viewport": rainlib(directory / "short-final"),
        "scrolled_viewport": rainlib(directory / "scrolled-final"),
    }
    if (directory / "baseline" / "short" / "initial.wire").exists():
        _, old = wire(directory / "baseline" / "short")
        old_tree = list(tree(old["root"]))
        old_nav = next(n for n, _ in old_tree if n.get("tag") == "nav")
        assert all("backdropCapture" not in n for n, _ in old_tree)
        receipt["baseline"] = {"layers": len(old_tree), "max_depth": max(d for _, d in old_tree),
                               "navigation_depth": max(d for _, d in tree(old_nav))}
        assert receipt["baseline"]["max_depth"] > receipt["short_viewport"]["max_depth"]
    font_comparison = comparison(directory)
    if font_comparison:
        receipt["headline_ink_pixels"] = font_comparison
    text = json.dumps(receipt, indent=2) + "\n"
    (directory / "receipt.json").write_text(text)
    print(text, end="")


if __name__ == "__main__":
    main()
