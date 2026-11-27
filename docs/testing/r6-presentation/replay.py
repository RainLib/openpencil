#!/usr/bin/env python3
"""Replay trusted Orca browser input against the loopback CanvasKit harness."""
import argparse
import hashlib
import json
import shutil
import subprocess
import time
import urllib.request
from pathlib import Path
from urllib.parse import urlsplit


def orca(*args):
    process = subprocess.run(["orca", *map(str, args), "--json"], capture_output=True, text=True, timeout=25)
    reply = json.loads(process.stdout)
    if not reply["ok"]:
        raise RuntimeError(reply)
    return reply["result"]


class Replay:
    def __init__(self, url, output, case):
        base = url if urlsplit(url).path.endswith(".html") else url.rstrip("/") + "/"
        self.url = f"{base}?theme=dark&locale=en-US&case={case}"
        self.output = output
        self.case = case
        self.page = orca("tab", "create", "--url", self.url)["browserPageId"]
        self.now = 0

    def on_page(self, *args, check_url=True):
        source = ["--expect-url", self.url] if check_url else []
        return orca(*args, "--page", self.page, *source)

    def view(self, width, height):
        self.on_page("viewport", "--width", width, "--height", height, "--scale", 2, check_url=False)
        self.tick()
        state = self.eval("r6.inspect()")
        assert [state["width"], state["height"], state["dpr"]] == [width, height, 2], state

    def eval(self, expression):
        return json.loads(self.on_page("eval", "--expression", expression)["result"])

    def start(self, load=True):
        deadline = time.monotonic() + 40
        while not self.eval("!!window.r6"):
            if time.monotonic() >= deadline:
                raise RuntimeError("CanvasKit mount timed out")
            time.sleep(0.3)
        self.view(1298, 1029)
        if load:
            self.eval(f'(async()=>{{await r6.load("{self.case}"); return true}})()')
        self.tick(300)

    def move(self, x, y):
        self.on_page("mouse", "move", "--x", round(x), "--y", round(y))

    def click(self, x, y, tick=True):
        self.move(x, y)
        self.on_page("mouse", "down", "--button", "left")
        self.on_page("mouse", "up", "--button", "left")
        if tick:
            self.tick()

    def key(self, key):
        self.on_page("keypress", "--key", key)
        self.tick()

    def tick(self, now=None):
        if now is not None:
            self.now = now
        self.eval(f"(async()=>{{await r6.tick({self.now}); return true}})()")

    def sample(self, points=(), colors=()):
        return self.eval(f"r6.sample({json.dumps(points)}, {json.dumps(colors)})")

    def record(self, label, points=(), colors=()):
        state = self.eval("r6.inspect()")
        payload = {**state, **self.sample(points, colors)}
        name = f"{self.case}-{label}"
        (self.output / f"{name}.json").write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n")
        pic = self.on_page("screenshot", check_url=False)["path"]
        shutil.copyfile(pic, self.output / f"{name}.png")
        print("captured", name, flush=True)
        return payload

    def finish(self):
        state = self.eval("r6.inspect()")
        assert state["events"], "no browser input was delivered"
        assert all(e["trusted"] for e in state["events"]), state["events"]
        (self.output / f"{self.case}-events.json").write_text(json.dumps(state["events"], indent=2) + "\n")

    def close(self):
        orca("tab", "close", "--page", self.page)


def carry_slide(deck, label, color, bounds=None):
    state = deck.record(label, colors=[color])
    assert "Exit presentation" in state["controls"] and "Slides" not in state["controls"], state["controls"]
    actual = state["colorBounds"][color]
    assert actual and actual[4] > 1000, actual
    if bounds:
        assert all(abs(a-b) <= 0.5 for a, b in zip(actual, bounds)), (actual, bounds)
    return state


def run_deck(deck):
    deck.start()
    # Document pages, not deck-slide navigation. These are the fixture's
    # "Editor sample" and "Empty canvas" rows in the Layers tab.
    deck.click(272, 77)
    deck.click(70, 180)
    empty = deck.record("empty-page", colors=["cccccc", "28375e"])
    assert not empty["colorBounds"]["28375e"] or empty["colorBounds"]["28375e"][4] < 1000, empty
    deck.click(70, 148)
    assert deck.sample(colors=["cccccc"])["colorBounds"]["cccccc"] is not None
    deck.click(110, 275)  # select Rectangle, without moving the camera
    deck.click(300, 77)   # Slides tab
    deck.tick(650)
    before = deck.record("editor-before", colors=["cccccc"])

    deck.click(1264, 26)  # the real Play / Start presentation action
    carry_slide(deck, "slide-1", "ffffff", [40, 115, 1258, 914])
    deck.key("ArrowRight")
    carry_slide(deck, "slide-2", "28375e", [40, 115, 1258, 914])
    deck.click(1240, 1003)
    carry_slide(deck, "mouse-back", "ffffff", [40, 115, 1258, 914])
    deck.click(1208, 1003)
    carry_slide(deck, "actual-size", "ffffff", [329, 305, 969, 724])
    deck.key("0")
    carry_slide(deck, "keyboard-fit", "ffffff", [40, 115, 1258, 914])

    deck.key("Escape")
    after = deck.record("editor-returned", colors=["cccccc"])
    assert before["colorBounds"] == after["colorBounds"], (before["colorBounds"], after["colorBounds"])
    assert before["pressed"] == after["pressed"]
    assert after["focus"] == "BODY" and "Slides" in after["controls"]

    # A design-mode arrow must now nudge the existing selection. Undo is
    # sent by the browser as a real shortcut, not called through the host.
    deck.key("ArrowRight")
    nudged = deck.record("editor-nudged", colors=["cccccc"])
    assert nudged["colorBounds"] != after["colorBounds"], "editor selection did not receive the nudge"
    deck.key("Meta+z")
    undone = deck.record("editor-undone", colors=["cccccc"])
    assert undone["colorBounds"] == before["colorBounds"], "edit did not undo"

    deck.click(1264, 26)
    carry_slide(deck, "reopened", "ffffff", [40, 115, 1258, 914])
    deck.click(1272, 26)
    full = deck.record("fullscreen")
    assert full["fullscreen"] and "Exit fullscreen" in full["controls"]
    deck.key("Escape")
    for _ in range(10):
        if not deck.eval("r6.inspect().fullscreen"):
            break
        deck.tick()
    state = deck.record("fullscreen-returned")
    assert not state["fullscreen"] and "Exit presentation" not in state["controls"]
    assert any(e["type"] == "fullscreenchange" and e["fullscreen"] for e in state["events"])

    deck.view(1298, 1029)
    deck.click(1264, 26)
    deck.view(390, 844)
    carry_slide(deck, "narrow-slide-1", "ffffff", [39, 319.5, 351, 524.5])
    deck.key("ArrowRight")
    carry_slide(deck, "narrow-slide-2", "28375e", [39, 319.5, 351, 524.5])
    deck.click(332, 818)
    carry_slide(deck, "narrow-mouse-back", "ffffff", [39, 319.5, 351, 524.5])
    deck.click(26, 26)
    assert "Exit presentation" not in deck.record("narrow-exited")["controls"]


def run_prototype(proto):
    proto.start()
    proto.click(1264, 26)
    proto.tick(900)  # the settled first frame starts the existing mount lifecycle
    a = proto.sample(colors=["f2f6fb"])
    assert a["colorBounds"]["f2f6fb"], "A's authored background did not paint"
    assert "Exit preview" in proto.eval("r6.inspect().controls")

    left, top, right, bottom = proto.eval("r6.solidBounds(650, 567)")
    scale = (right - left) / 272
    assert abs(bottom - top - 48 * scale) < 1, [left, top, right, bottom]

    def a_pos(x, y):
        return (left + (x - 24) * scale, top + (y - 408) * scale)

    shader, vector = a_pos(160, 145), a_pos(34, 231)
    phases = [proto.record("a-0000", [shader, vector], ["f2f6fb"])["samples"]]
    for dt in [400, 600]:
        proto.tick(900 + dt)
        phases.append(proto.record(f"a-{dt:04}", [shader, vector])["samples"])
    assert len({tuple(color[0]) for color in phases}) == 3, phases
    assert phases[0][1] != phases[1][1], phases

    bound, local = a_pos(282, 312), a_pos(282, 360)
    before = proto.sample([bound, local])["samples"]
    proto.click(*a_pos(268, 312))
    proto.tick(1700)
    proto.click(*a_pos(268, 360))
    proto.tick(1900)
    checked = proto.record("a-toggles-on", [bound, local])["samples"]
    assert checked[0] != before[0] and checked[1] != before[1], (before, checked)

    mounted = 1950
    proto.tick(mounted)
    proto.click(*a_pos(160, 432))
    probe_inner = a_pos(160, 269)
    probe_outer = a_pos(32, 124)
    b_samples = []
    for dt in [0, 400, 600, 800]:
        proto.tick(mounted + dt)
        b_samples.append(
            proto.record(f"b-{dt:04}", [probe_inner, probe_outer], ["faf6ef"])["samples"]
        )
    assert len({tuple(color[0]) for color in b_samples}) == 4, b_samples
    assert b_samples[-1][1] == [250, 246, 239, 255], b_samples
    proto.click(*a_pos(160, 432))
    proto.tick(mounted + 1700)
    back = proto.record("a-returned", [bound, local], ["f2f6fb"])
    assert back["samples"] == [checked[0], before[1]], (back["samples"], checked, before)
    assert back["colorBounds"]["f2f6fb"] is not None

    proto.key("Escape")
    proto.tick(mounted + 2000)
    assert "Exit preview" not in proto.record("editor-returned")["controls"]
    # A second session uses authored defaults, never the prior runtime state.
    proto.click(1264, 26)
    proto.tick(mounted + 2300)
    fresh = proto.record("fresh-a", [bound, local])
    assert fresh["samples"] == before, (fresh["samples"], before)
    proto.key("Escape")
    proto.tick(mounted + 2600)
    proto.record("editor-final")


def source_hash(url, fixture):
    with urllib.request.urlopen(f"{url.rstrip('/')}/{fixture}.op", timeout=5) as response:
        return hashlib.sha256(response.read()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("url", help="loopback server serving the prepared site")
    parser.add_argument("output", type=Path)
    parser.add_argument("--case", choices=["deck", "prototype", "both"], default="both")
    args = parser.parse_args()
    if not args.url.startswith("http://127.0.0.1:"):
        parser.error("the replay runs only against your loopback staging server")
    args.output.mkdir(parents=True, exist_ok=True)
    result = {}
    for case, play in [("deck", run_deck), ("prototype", run_prototype)]:
        if args.case not in (case, "both"):
            continue
        before = source_hash(args.url, case)
        replay = Replay(args.url, args.output, case)
        try:
            play(replay)
            replay.finish()
        finally:
            replay.close()
        after = source_hash(args.url, case)
        assert before == after, "the staged source changed"
        result[case] = {"status": "pass", "source_sha256_before": before, "source_sha256_after": after}
    (args.output / "replay-result.json").write_text(json.dumps(result, indent=2) + "\n")


if __name__ == "__main__":
    main()
