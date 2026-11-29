#!/usr/bin/env python3
"""Generate the editable desktop starter from primitives and local component refs."""

import argparse
import json
import math
from pathlib import Path


ASSET = Path(__file__).resolve().parents[1] / "crates/op-host-desktop/assets/starter-library.op"
PAGE = "starter-components"
CATALOG = "starter-catalog"
PAPER = "#F2F2F2"
WHITE = "#FFFFFF"
INK = "#202A35"
MUTED = "#536272"
LINE = "#D5DDE3"
SOFT = "#E8EDF0"
WASH = "#F8FAFB"
ACCENT = "#245C7B"
ACCENT_SOFT = "#DCECF6"
TEAL = "#245E56"
TEAL_SOFT = "#DCECE6"
AMBER = "#754714"
AMBER_SOFT = "#F8E9CF"


def json_line(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


def fill(color):
    return [{"type": "solid", "color": color}]


def stroke(color, thickness=1):
    return {"align": "inside", "thickness": thickness, "fill": fill(color)}


def shadow():
    return [{"type": "shadow", "offsetX": 0, "offsetY": 5,
             "blur": 18, "spread": 0, "color": "#202A3518"}]


def node(kind, key, name, x, y, w=None, h=None, **props):
    result = {"type": kind, "id": key, "name": name, "x": x, "y": y}
    if w is not None:
        result.update(width=w, height=h)
    return dict(result, **props)


def txt(key, value, x, y, w, size=22, *, color=INK, weight=450, name=None,
        h=None, align="left"):
    return node(
        "text", key, name or value.replace("\n", " "), x, y, w, h or math.ceil(size * 1.35),
        content=value, fontFamily="Inter", fontSize=size, fontWeight=weight,
        textGrowth="fixed-width-height", textAlign=align, textAlignVertical="middle",
        fill=fill(color),
    )


def rectangle(key, name, x, y, w, h, color, radius=0, edge=None):
    item = node("rectangle", key, name, x, y, w, h, fill=fill(color))
    if radius:
        item["cornerRadius"] = radius
    if edge:
        item["stroke"] = stroke(edge)
    return item


def dot(key, x, y, diameter, color):
    return node("ellipse", key, "Dot", x, y, diameter, diameter, fill=fill(color))


def frame(key, name, x, y, w, h, children, *, color=None, radius=0, edge=None,
          reusable=False, raised=False):
    item = node("frame", key, name, x, y, w, h, layout="none")
    if color:
        item["fill"] = fill(color)
    if radius:
        item["cornerRadius"] = radius
    if edge:
        item["stroke"] = stroke(edge)
    if raised:
        item["effects"] = shadow()
    if reusable:
        item["reusable"] = True
    return dict(item, children=children)


def ref(key, name, master, x, y, overrides=None):
    props = {"ref": master}
    if overrides:
        props["descendants"] = overrides
    return node("ref", key, name, x, y, **props)


def variant_set(key, name, x, y, w, h, axis, variants, roles):
    # The editor pairs descendants by stored IDs, not by label content.
    first = variants[0][1]["id"]
    metadata = {
        "version": 1,
        "axes": [{"name": axis, "values": [label for label, _ in variants]}],
        "members": [
            {"componentId": item["id"], "choices": [index],
             "links": {f"{first}-{role}": f"{item['id']}-{role}" for role in roles}}
            for index, (_, item) in enumerate(variants)
        ],
    }
    return node("group", key, name, x, y, w, h, layout="none",
                explain="op:component-variants " + json_line(metadata),
                children=[item for _, item in variants])


def rule(key, x, y, width, color=LINE):
    return rectangle(key, "Divider", x, y, width, 2, color)


def section(key, value, y, width):
    return txt(key, value, 0, y, width, 28, weight=690)


def column_heading(key, index, value, caption, width):
    return [
        txt(f"{key}-index", index, 0, 7, 48, 21, weight=700, color=ACCENT),
        txt(f"{key}-heading", value, 58, 0, width - 58, 38, weight=720),
        txt(f"{key}-caption", caption, 0, 60, width, 23, color=MUTED),
    ]


def pagination():
    key = "cat-pagination"
    return frame(key, "Tables / Pagination", 220, 159, 440, 46, [
        txt(f"{key}-previous", "‹  Prev", 5, 0, 90, 21, color=MUTED, h=46),
        txt(f"{key}-current", "1", 102, 0, 46, 22, weight=700, color=ACCENT,
            align="center", h=46),
        rectangle(f"{key}-active", "Current page", 102, 0, 46, 46, ACCENT_SOFT, 23),
        txt(f"{key}-second", "2", 157, 0, 46, 22, align="center", h=46),
        txt(f"{key}-third", "3", 209, 0, 46, 22, align="center", h=46),
        txt(f"{key}-ellipsis", "…", 271, 0, 46, 22, color=MUTED, align="center", h=46),
        txt(f"{key}-next", "Next  ›", 341, 0, 95, 21, weight=670, align="right", h=46),
    ], reusable=True)


def table_scaffold():
    key = "cat-table-scaffold"
    bands = [("Header", 12), ("Row group", 58), ("Footer", 104)]
    return frame(key, "Tables / Scaffold", 0, 291, 660, 150, [
        *(txt(f"{key}-label-{i}", label, 28, y + 2, 564, 19, color=MUTED, weight=590)
          for i, (label, y) in enumerate(bands)),
        *(rectangle(f"{key}-band-{i}", label, 12, y, 636, 34, bg, 6)
          for i, ((label, y), bg) in enumerate(zip(bands, [SOFT, WASH, SOFT]))),
    ], color=WHITE, radius=16, edge=LINE, reusable=True)


def records_table():
    row = "cat-record-row"
    columns = [(24, 203), (243, 116), (370, 120), (512, 120)]
    name_x, name_width = columns[0]
    headers = [
        txt(f"cat-table-h-{i}", label, x, 61, w, 18, weight=700, color=MUTED)
        for i, (label, (x, w)) in enumerate(zip(("RECORD", "STATUS", "OWNER", "UPDATED"), columns))
    ]
    example = frame(row, "Tables / Record row", 0, 99, 660, 48, [
        txt(f"{row}-name", "Dock survey", name_x, 0, name_width, 22,
            weight=610, h=48),
        txt(f"{row}-status", "Ready", 246, 9, 104, 18, weight=650, color=TEAL,
            align="center", h=30),
        rectangle(f"{row}-tag", "Status background", 246, 9, 104, 30, TEAL_SOFT, 15),
        txt(f"{row}-owner", "Morgan", 370, 0, 120, 21, color=MUTED, h=48),
        txt(f"{row}-updated", "21 Nov", 512, 0, 120, 21, color=MUTED, h=48),
        rule(f"{row}-rule", 0, 46, 660),
    ], reusable=True)
    data = [
        ("map", "Route map", "Review", "Sam", "20 Nov", AMBER, AMBER_SOFT),
        ("markers", "Marker inventory", "Ready", "Riley", "19 Nov", TEAL, TEAL_SOFT),
        ("checklist", "Safety checklist", "Queued", "Jo", "18 Nov", ACCENT, ACCENT_SOFT),
        ("access", "Access survey", "Ready", "Avery", "17 Nov", TEAL, TEAL_SOFT),
        ("photos", "Photo batch", "Review", "Casey", "16 Nov", AMBER, AMBER_SOFT),
    ]
    instances = [
        ref(f"cat-record-{slug}", name, row, 0, 147 + 48 * i, {
            f"{row}-name": {"content": name}, f"{row}-owner": {"content": owner},
            f"{row}-updated": {"content": date}, f"{row}-tag": {"fill": fill(bg)},
            f"{row}-status": {"content": status, "fill": fill(ink)},
        })
        for i, (slug, name, status, owner, date, ink, bg) in enumerate(data)
    ]
    return frame("cat-table", "Tables / Records table", 0, 550, 660, 459, [
        txt("cat-table-title", "Inventory log", 24, 12, 420, 29, weight=720),
        txt("cat-table-batch", "NOV / 06", 511, 16, 117, 20, color=MUTED, align="right"),
        *headers, rectangle("cat-table-header", "Column header band", 0, 55, 660, 44, SOFT),
        example, *instances,
        txt("cat-table-total", "1–6 of 24", 24, 400, 160, 21, color=MUTED, h=46),
        ref("cat-table-pager", "Inventory pagination", "cat-pagination", 197, 400),
    ], color=WHITE, radius=19, edge=LINE, reusable=True)


def card():
    key = "cat-card"
    return frame(key, "Cards / Record summary", 0, 1133, 318, 230, [
        txt(f"{key}-tag", "COLLECTION", 24, 19, 266, 17, weight=700, color=ACCENT),
        txt(f"{key}-title", "Field inventory", 24, 52, 270, 26, weight=720),
        txt(f"{key}-body", "Six records to review.", 24, 96, 270, 20, color=MUTED),
        ref(f"{key}-action", "Summary action", "cat-action-outline", 24, 157,
            {"cat-action-outline-label": {"content": "Inspect"}}),
    ], color=WHITE, radius=19, edge=LINE, reusable=True)


def surface_set():
    variants = [
        ("Base", "base", WHITE, False, "Default page card"),
        ("Raised", "raised", WHITE, True, "Overlays and popovers"),
        ("Muted", "muted", SOFT, False, "Grouped content"),
        ("Inset", "inset", "#E3EBEE", False, "Within a container"),
    ]
    masters = []
    for i, (label, slug, bg, raised, caption) in enumerate(variants):
        key = f"cat-surface-{slug}"
        masters.append((label, frame(
            key, f"Surfaces / {label}", i % 2 * 342, i // 2 * 182, 318, 160, [
                txt(f"{key}-label", label, 23, 31, 270, 28, weight=700),
                txt(f"{key}-caption", caption, 23, 83, 270, 20, color=MUTED),
            ], color=bg, radius=20, edge=LINE, reusable=True, raised=raised,
        )))
    return variant_set("cat-surface-set", "Surfaces / Treatment variants",
                       0, 1504, 660, 342, "Treatment", masters, ("label", "caption"))


def action_set():
    variants = [
        ("Primary", "primary", ACCENT, WHITE, None),
        ("Outline", "outline", WHITE, ACCENT, LINE),
        ("Disabled", "disabled", SOFT, MUTED, None),
    ]
    masters = []
    for i, (label, slug, bg, ink, edge) in enumerate(variants):
        key = f"cat-action-{slug}"
        masters.append((label, frame(
            key, f"Actions / Button · {label}", i * 217, 0, 194, 55, [
                txt(f"{key}-label", label, 10, 0, 174, 22, weight=670, color=ink,
                    align="center", h=55, name="Button label"),
            ], color=bg, radius=12, edge=edge, reusable=True,
        )))
    return variant_set("cat-action-set", "Actions / Button variants", 0, 2344, 660, 55, "Style",
                       masters, ("label",))


def data_column():
    width = 660
    return frame("cat-data", "01 · Data & surfaces", 44, 244, width, 2570, [
        *column_heading("cat-data", "01", "Data & surfaces",
                        "Lists, cards and reusable layout parts.", width),
        section("cat-pager-caption", "Pagination & footer", 114, width),
        txt("cat-pager-count", "1–6 of 24 records", 0, 161, 210, 21, color=MUTED, h=44),
        pagination(),
        section("cat-scaffold-caption", "Table structure", 248, width), table_scaffold(),
        section("cat-table-caption", "Table example", 503, width), records_table(),
        section("cat-card-caption", "Cards", 1071, width),
        card(),
        ref("cat-card-team", "Record summary / Shared routes", "cat-card", 342, 1133, {
            "cat-card-tag": {"content": "WORKSPACE"},
            "cat-card-title": {"content": "Shared routes"},
            "cat-card-body": {"content": "Three routes in review."},
        }),
        section("cat-surface-caption", "Surfaces", 1420, width),
        txt("cat-surface-deck", "Four treatments from one variant family.", 0, 1458, width, 22, color=MUTED),
        surface_set(),
        section("cat-assembly-caption", "Surface in context", 1916, width),
        ref("cat-surface-preview", "Raised surface / Collection intro", "cat-surface-raised", 0, 1975, {
            "cat-surface-raised-label": {"content": "Team workspace"},
            "cat-surface-raised-caption": {"content": "Updated this morning"},
        }),
        ref("cat-surface-notice", "Inset surface / Notes", "cat-surface-inset", 342, 1975, {
            "cat-surface-inset-label": {"content": "Review notes"},
            "cat-surface-inset-caption": {"content": "Visible to the crew"},
        }),
        section("cat-actions-caption", "Action variants", 2231, width),
        txt("cat-actions-deck", "Switch Style on the sample without losing its label.", 0, 2272, width, 22, color=MUTED),
        action_set(),
        ref("cat-action-demo", "Sample / Add record", "cat-action-primary", 0, 2450,
            {"cat-action-primary-label": {"content": "Add record"}}),
        txt("cat-actions-sample-caption", "Instance with a label override", 222, 2453, 410, 21,
            color=MUTED, h=50),
    ])


def field(key, name, label, value, x, y, width, *, hint=None, tail=None, ink=MUTED):
    h = 129 if hint else 99
    return frame(key, f"Forms / {name}", x, y, width, h, [
        txt(f"{key}-label", label, 0, 0, width, 21, weight=640),
        txt(f"{key}-value", value, 15, 37, width - (59 if tail else 30), 22, color=ink, h=50),
        *([txt(f"{key}-tail", tail, width - 52, 37, 41, 23, weight=650, color=MUTED,
               align="center", h=50)] if tail else []),
        rectangle(f"{key}-box", "Input outline", 0, 37, width, 50, WHITE, 11, LINE),
        *([txt(f"{key}-help", hint, 0, 95, width, 19, color=MUTED)] if hint else []),
    ], reusable=True)


def stepper():
    key = "cat-stepper"
    return frame(key, "Forms / Number stepper", 0, 328, 211, 99, [
        txt(f"{key}-label", "Quantity", 0, 0, 211, 21, weight=640),
        txt(f"{key}-minus", "−", 0, 37, 49, 22, color=MUTED, align="center", h=50),
        txt(f"{key}-number", "3", 51, 37, 109, 22, align="center", h=50),
        txt(f"{key}-plus", "+", 162, 37, 49, 23, weight=650, align="center", h=50),
        rectangle(f"{key}-minus-rule", "Divider", 48, 44, 2, 36, LINE),
        rectangle(f"{key}-plus-rule", "Divider", 161, 44, 2, 36, LINE),
        rectangle(f"{key}-box", "Input outline", 0, 37, 211, 50, WHITE, 11, LINE),
    ], reusable=True)


def code_input():
    key = "cat-code"
    digits = ["5", "8", "2", "", "", ""]
    cells = [(i * 78 + (12 if i > 2 else 0), digit) for i, digit in enumerate(digits)]
    return frame(key, "Forms / Verification code", 0, 626, 488, 106, [
        txt(f"{key}-label", "Verification code", 0, 0, 488, 21, weight=640),
        *(txt(f"{key}-digit-{i}", digit, x, 34, 59, 23, weight=680, align="center", h=55)
          for i, (x, digit) in enumerate(cells) if digit),
        *(rectangle(f"{key}-cell-{i}", f"Digit {i + 1}", x, 34, 59, 55, WHITE, 11, LINE)
          for i, (x, _) in enumerate(cells)),
        txt(f"{key}-separator", "–", 215, 34, 31, 20, color=MUTED, align="center", h=55),
    ], reusable=True)


def slider():
    key = "cat-slider"
    return frame(key, "Forms / Slider", 0, 767, 488, 107, [
        txt(f"{key}-label", "Reminder volume", 0, 0, 388, 21, weight=640),
        txt(f"{key}-value", "64%", 410, 0, 78, 21, weight=650, align="right"),
        rectangle(f"{key}-thumb", "Thumb", 286, 45, 39, 27, WHITE, 13, ACCENT),
        rectangle(f"{key}-value-track", "Selected track", 0, 49, 312, 19, ACCENT, 9),
        rectangle(f"{key}-track", "Track", 0, 49, 488, 19, SOFT, 9, LINE),
    ], reusable=True)


def choice_controls():
    key = "cat-choice"
    mark, mode = f"{key}-mark", f"{key}-switch"
    return frame(key, "Forms / Choice controls", 0, 982, 488, 202, [
        txt(f"{key}-day", "Daily", 41, 7, 150, 21, h=35),
        dot(f"{key}-picked", 9, 20, 13, ACCENT),
        rectangle(f"{key}-radio-day", "Selected radio", 0, 11, 31, 31, WHITE, 15, ACCENT),
        txt(f"{key}-week", "Weekly", 282, 7, 165, 21, h=35),
        rectangle(f"{key}-radio-week", "Unselected radio", 241, 11, 31, 31, WHITE, 15, LINE),
        txt(f"{mark}-tick", "✓", 0, 74, 31, 19, color=WHITE, weight=700, align="center", h=31),
        rectangle(f"{mark}-box", "Checked", 0, 74, 31, 31, ACCENT, 8),
        txt(f"{mark}-label", "Include archived", 42, 72, 398, 21, h=35),
        txt(f"{mode}-label", "Send reminders", 75, 145, 344, 21, h=35),
        dot(f"{mode}-thumb", 33, 146, 28, WHITE),
        rectangle(f"{mode}-track", "Switch on", 0, 142, 66, 36, ACCENT, 18),
    ], reusable=True)


def alert(key, tone, title, body, color, soft, y):
    return frame(key, f"Dialogs / Alert · {tone}", 0, y, 488, 228, [
        txt(f"{key}-mark", "!" if tone == "Caution" else "i", 24, 20, 41, 24,
            weight=730, color=color, align="center", h=41),
        rectangle(f"{key}-badge", "Tone marker", 24, 20, 41, 41, soft, 20),
        txt(f"{key}-title", title, 24, 71, 441, 26, weight=725),
        txt(f"{key}-body", body, 24, 104, 440, 21, color=MUTED, h=52),
        ref(f"{key}-go", "Dialog action", "cat-action-primary", 270, 154,
            {"cat-action-primary-label": {"content": "Continue"}}),
        ref(f"{key}-cancel", "Cancel action", "cat-action-outline", 66, 154,
            {"cat-action-outline-label": {"content": "Cancel"}}),
    ], color=WHITE, radius=21, edge=LINE, reusable=True, raised=True)


def modal():
    key = "cat-modal"
    return frame(key, "Dialogs / Form modal", 0, 2134, 488, 273, [
        txt(f"{key}-title", "Create a collection", 24, 17, 440, 28, weight=720),
        txt(f"{key}-body", "Keep related records in one place.", 24, 60, 440, 21, color=MUTED),
        txt(f"{key}-field-label", "Collection name", 24, 106, 440, 20, weight=640),
        txt(f"{key}-field-value", "Weekend routes", 39, 141, 408, 22, color=MUTED, h=50),
        rectangle(f"{key}-field", "Input outline", 24, 141, 440, 50, WASH, 10, LINE),
        ref(f"{key}-confirm", "Create action", "cat-action-primary", 270, 201,
            {"cat-action-primary-label": {"content": "Create"}}),
        ref(f"{key}-cancel", "Cancel action", "cat-action-outline", 66, 201,
            {"cat-action-outline-label": {"content": "Cancel"}}),
    ], color=WHITE, radius=21, edge=LINE, reusable=True, raised=True)


def forms_column():
    width = 488
    caution = alert("cat-alert-caution", "Caution", "Archive this collection?",
                    "It leaves the active inventory.", AMBER, AMBER_SOFT, 0)
    notice = alert("cat-alert-notice", "Notice", "Continue without a draft?",
                   "Unpublished changes stay on this device.", ACCENT, ACCENT_SOFT, 264)
    return frame("cat-forms", "02 · Fields & dialogs", 748, 244, width, 2810, [
        *column_heading("cat-forms", "02", "Fields & dialogs", "Inputs, choices and feedback.", width),
        section("cat-input-caption", "Field specimens", 114, width),
        field("cat-field", "Text field", "Batch name", "Harbor views", 0, 159, width,
              hint="Use a recognizable name.", ink=INK),
        stepper(), field("cat-search", "Search field", "Search", "Find a record", 235, 328, 253),
        field("cat-select", "Select field", "Region", "Coast", 0, 468, width,
              hint="Choose an inventory region.", tail="⌄", ink=INK),
        code_input(), slider(),
        section("cat-choice-caption", "Choice controls", 916, width), choice_controls(),
        section("cat-alert-caption", "Alert dialogs", 1238, width),
        variant_set("cat-alert-set", "Dialogs / Alert variants", 0, 1290, width, 492, "Tone",
                    [("Caution", caution), ("Notice", notice)], ("title", "body")),
        ref("cat-alert-review", "Alert / Publish review", "cat-alert-notice", 0, 1818, {
            "cat-alert-notice-title": {"content": "Send the inventory?"},
            "cat-alert-notice-body": {"content": "The field team gets the current version."},
        }),
        section("cat-modal-caption", "Modal", 2070, width),
        modal(),
        ref("cat-modal-example", "Form modal / Add a route", "cat-modal", 0, 2444, {
            "cat-modal-title": {"content": "Add a route"},
            "cat-modal-body": {"content": "Start a list for the next field visit."},
            "cat-modal-field-label": {"content": "Route name"},
            "cat-modal-field-value": {"content": "North ridge"},
        }),
    ])


def catalog():
    return frame(CATALOG, "OpenPencil Starter / Component catalog", 0, 800, 1280, 3140, [
        txt("cat-kicker", "OPENPENCIL STARTER   /   DOCUMENT COMPONENTS", 44, 28, 930, 22,
            color=ACCENT, weight=710),
        txt("cat-title", "Component catalog", 44, 61, 1192, 60, weight=760),
        txt("cat-subtitle", "Editable patterns for inventory, collection and review.", 44, 144, 1192, 26,
            color=MUTED),
        rule("cat-intro-rule", 44, 205, 1192),
        data_column(), forms_column(),
        rule("cat-end-rule", 44, 3001, 660),
        txt("cat-outro", "END OF CATALOG", 44, 3020, 440, 18, weight=710, color=ACCENT),
        txt("cat-outro-note", "Save As to edit or insert document components.", 44, 3060, 660, 23,
            color=MUTED),
    ])


def render_tree(item, depth):
    padding = "  " * depth
    if "children" not in item:
        return padding + json_line(item)
    props = {key: value for key, value in item.items() if key != "children"}
    children = ",\n".join(render_tree(child, depth + 1) for child in item["children"])
    return f'{padding}{json_line(props)[:-1]},"children":[\n{children}\n{padding}]}}'


def generate(source):
    original = json.loads(source)
    pages = original.get("pages")
    if pages:
        if len(pages) != 1 or pages[0]["id"] != PAGE or original["children"]:
            raise ValueError("expected the managed starter page and no extra roots")
        roots = pages[0]["children"]
        expected = ["starter-overview", CATALOG]
    else:
        roots = original["children"]
        expected = ["starter-overview"]
    if [root["id"] for root in roots] != expected:
        raise ValueError("unexpected top-level nodes in the managed starter asset")
    page = {"id": PAGE, "name": "Components", "backgroundColor": PAPER,
            "children": [roots[0], catalog()]}
    header = {key: value for key, value in original.items() if key not in {"pages", "children"}}
    return f'{json_line(header)[:-1]},"children":[],"pages":[\n{render_tree(page, 1)}\n]}}\n'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="verify without rewriting the asset")
    args = parser.parse_args()
    source = ASSET.read_text(encoding="utf-8")
    generated = generate(source)
    if args.check:
        if generated != source:
            parser.exit(1, "starter asset is out of date; run python3 tools/generate-starter-catalog.py\n")
        print("starter catalog matches the generator")
    else:
        ASSET.write_text(generated, encoding="utf-8")


if __name__ == "__main__":
    main()
