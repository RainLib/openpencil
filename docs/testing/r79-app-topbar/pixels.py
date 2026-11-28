#!/usr/bin/env python3
"""Make lossless measured pairs or check candidate captures against them."""

import argparse
import json
from pathlib import Path

from PIL import Image, ImageChops


SIZES = {"narrow": (820, 900), "wide": (1298, 1029)}
THEMES = ("dark", "light")
DPR = 2
GUTTER = 12  # physical pixels, never reflow or scale either editor
STRIP = 96  # CSS px, includes the top of the sidebar and the canvas boundary


def image(path):
    return Image.open(path).convert("RGB")


def crop(im, left, top, right, bottom):
    return im.crop(tuple(x * DPR for x in (left, top, right, bottom)))


def at(im, x, y):
    return im.getpixel((int(x * DPR), int(y * DPR)))


def join(images, file):
    width = sum(im.width for im in images) + (len(images) - 1) * GUTTER
    canvas = Image.new("RGB", (width, max(im.height for im in images)), (96, 96, 96))
    x = 0
    for im in images:
        canvas.paste(im, (x, 0))
        x += im.width + GUTTER
    canvas.save(file, optimize=True)


def no_change(a, b, msg):
    assert not ImageChops.difference(a, b).getbbox(), msg


def changed(a, b, msg):
    assert ImageChops.difference(a, b).getbbox(), msg


def write_facts(file, facts):
    # Keep each measured row on one line while leaving cases and field names
    # scannable. A fully expanded CSS receipt exceeds the repo's file limit.
    def dump(value):
        return json.dumps(value, ensure_ascii=False)

    cases = []
    for name, fact in facts.items():
        lines = []
        for key, value in fact.items():
            if isinstance(value, list) and value and isinstance(value[0], (dict, list)):
                entries = ",\n".join("      " + dump(entry) for entry in value)
                lines.append(f"    {dump(key)}: [\n{entries}\n    ]")
            else:
                lines.append(f"    {dump(key)}: {dump(value)}")
        cases.append("  " + dump(name) + ": {\n" + ",\n".join(lines) + "\n  }")
    file.write_text("{\n" + ",\n".join(cases) + "\n}\n")


def pairs(root, evidence):
    evidence.mkdir(parents=True, exist_ok=True)
    facts = {}
    for size, (w, h) in SIZES.items():
        for theme in THEMES:
            case = f"{size}-{theme}"
            ref = root / f"reference-{case}"
            base = root / f"managed-base-{case}"
            pen, op = [image(p / "away.png") for p in (ref, base)]
            assert pen.size == op.size == (w * DPR, h * DPR)
            join([crop(im, 0, 0, w, STRIP) for im in (pen, op)], evidence / f"baseline-{case}.png")
            a = json.loads((ref / "away.json").read_text())
            b = json.loads((base / "away.json").read_text())
            focus_path = root / f"focus-reference-{case}" / "focus.json"
            facts[case] = {
                "view": a["view"],
                "chrome": a["chrome"],
                "penOnline": a["online"],
                "penRow": a["dom"]["controls"],
                "penTitleAndStatus": a["dom"]["status"],
                "penTitleLineage": a["dom"]["titleLineage"],
                "productAccessibilityRow": b["row"],
                "penKeyboardFocus": json.loads(focus_path.read_text()) if focus_path.exists() else None,
                "penRestAtDivider133_26": at(pen, 133, 26),
                "productRestAtDivider136_26": at(op, 136, 26),
                "penRestBackground": at(pen, 0, 26),
                "productRestBackground": at(op, 0, 26),
                "penProjectsHover102_26": at(image(ref / "Dashboard-hover.png"), 102, 26),
                "productProjectsHover63_26": at(image(base / "Dashboard-hover.png"), 63, 26),
                "penProjectsHeld102_26": at(image(ref / "Dashboard-pressed.png"), 102, 26),
                "productProjectsHeld63_26": at(image(base / "Dashboard-pressed.png"), 63, 26),
            }
            if size == "narrow":
                join([crop(image(p / "Dashboard-hover.png"), 0, 0, 252, 52) for p in (ref, base)],
                     evidence / f"projects-hover-{theme}.png")
    pen_focus = root / "focus-reference-narrow-dark" / "pen.dev menu-focus.png"
    product_focus = root / "baseline-behaviors" / "file-focus.png"
    if pen_focus.exists() and product_focus.exists():
        join([crop(image(p), 0, 0, 260, 52) for p in (pen_focus, product_focus)], evidence / "file-focus.png")
    behavior = root / "baseline-behaviors" / "controls.json"
    if behavior.exists():
        behavior = json.loads(behavior.read_text())
        facts["productFileKeyboardNarrowDark"] = {
            "tabs": behavior["focusTabs"],
            "rowsAfterEnter": [r for r in behavior["fileEnter"] if r[2] == "menuitem"],
            "focusAfterEscape": behavior["fileEscapeFocus"],
        }
    write_facts(evidence / "measurements.json", facts)


def candidate(root, evidence, with_r83_navigation=False):
    for size, (w, h) in SIZES.items():
        for theme in THEMES:
            case = f"{size}-{theme}"
            comparison = image(evidence / f"baseline-{case}.png")
            pen = comparison.crop((0, 0, w * DPR, STRIP * DPR))
            base = comparison.crop((w * DPR + GUTTER, 0, comparison.width, STRIP * DPR))
            cur = image(root / case / "away.png")
            assert cur.size == (w * DPR, h * DPR), case
            bg = at(cur, 0, 26)
            assert at(cur, 54, 26) == at(cur, 96, 26) == bg, f"inactive gutters {case}"
            expected_line = (50, 50, 53) if theme == "dark" else (209, 209, 209)
            assert max(abs(x - y) for x, y in zip(at(cur, 133.5, 26), expected_line)) <= 8, f"identity divider {case}"
            reds = crop(cur, 142, 19, 208, 33).getchannel("R")
            low, high = reds.getextrema()
            assert (185 <= high <= 205 if theme == "dark" else low <= 24), f"neutral file label ink {case}: {low}–{high}"
            changed(crop(base, 0, 12, 137, 40), crop(cur, 0, 12, 137, 40), f"document group must visibly change {case}")
            if with_r83_navigation:
                # R83 owns the left sidebar pixels below the app bar. Keep a
                # separate negative over the neighboring canvas and allow
                # its measured half-pixel antialiasing at the header seam.
                no_change(crop(base, 300, 0, w, 51.5), crop(cur, 300, 0, w, 51.5),
                          f"right app row above the sidebar seam changed {case}")
                no_change(crop(base, 386, 51.5, w, 52), crop(cur, 386, 51.5, w, 52),
                          f"right app row outside the sidebar seam changed {case}")
                no_change(crop(base, 386.5, 52, w, 96), crop(cur, 386.5, 52, w, 96),
                          f"paint outside the new sidebar changed {case}")
            else:
                no_change(crop(base, 300, 0, w, 52), crop(cur, 300, 0, w, 52),
                          f"right app row changed {case}")
                no_change(crop(base, 0, 52, 380, 96), crop(cur, 0, 52, 380, 96),
                          f"rest sidebar shoulder changed {case}")
            for x in (54, 96, 133.5, 145):
                gap = image(root / case / f"gap-{x}.png")
                no_change(crop(cur, 0, 41, 260, 90), crop(gap, 0, 41, 260, 90), f"unexpected popup at {x}, {case}")
            hover = image(root / case / "Dashboard-hover.png")
            wash = at(hover, 102, 26)
            expected_wash = (42, 42, 44) if theme == "dark" else (231, 231, 231)
            assert max(abs(x - y) for x, y in zip(wash, expected_wash)) <= 3, f"Projects hover wash {case}: {wash}"
            dropdown = image(root / case / "import-open.png")
            changed(crop(cur, 58, 44, 72, 51), crop(dropdown, 58, 44, 72, 51), f"real relocated import popup {case}")
            dirty = image(root / case / "dirty-selected.png")
            changed(crop(cur, 212, 17, 266, 35), crop(dirty, 212, 17, 266, 35), f"dirty label on a real edit {case}")
            join([pen, base, crop(cur, 0, 0, w, STRIP)], root / f"comparison-{case}.png")
            print(f"{case} candidate row and negatives passed, Projects hover RGB {wash}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("mode", choices=("pairs", "check"))
    parser.add_argument("root", type=Path)
    parser.add_argument("--evidence", type=Path, default=Path(__file__).with_name("evidence"))
    parser.add_argument("--with-r83-navigation", action="store_true",
                        help="Use with the separately verified R83 sidebar redesign")
    args = parser.parse_args()
    if args.mode == "pairs":
        if args.with_r83_navigation:
            parser.error("--with-r83-navigation applies only to candidate checks")
        pairs(args.root, args.evidence)
    else:
        candidate(args.root, args.evidence, args.with_r83_navigation)


if __name__ == "__main__":
    main()
