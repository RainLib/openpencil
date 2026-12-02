#!/usr/bin/env python3
"""Verify Inspector text/focus hand-off using the isolated CanvasKit editor."""

import argparse
import shutil
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "docs/testing"))
from goodies_asset_center_replay import Replay, WIDE, until


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--daemon", type=Path, required=True)
    parser.add_argument("--bundle", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    args.daemon = args.daemon.resolve()
    replay = Replay(args)
    out = replay.output
    disk = out / "inspector-edit.op"
    shutil.copyfile(ROOT / "crates/op-host-native/tests/fixtures/r5-inspector.op", disk)
    narrow = {**WIDE, "w": 820, "h": 700}

    def xy():
        rectangle = replay.document()["children"][0]["children"][0]
        return rectangle["x"], rectangle["y"]

    def replace_text(value):
        replay.key("Meta+a")
        replay.input("type", "--input", value)

    try:
        replay.launch("r5-inspector", disk)
        replay.key("Meta+f")
        replay.update("find-input-focus", lambda ui: ui["focusId"] == "43201")
        replay.input("type", "--input", "Rectangle")
        replay.key("Enter")
        state = replay.update("selected-inspector", lambda ui: "2000" in ui["ids"])
        panel = state["ids"]["2000"]["box"]
        assert panel == [1069, 52, 221, 843], panel
        assert xy() == (58, 80), xy()
        replay.shot("01-selected", WIDE)

        replay.click(1126, 288)
        replay.update("property-x-takes-focus", lambda ui: ui["focusId"] == "op-ime-input")
        replace_text("72")
        replay.key("Tab")
        until(xy, lambda p: p == (72, 80), "Tab did not commit Inspector X")
        replay.update("property-y-keeps-ime", lambda ui: ui["focusId"] == "op-ime-input")
        replace_text("91")
        replay.key("Enter")
        until(xy, lambda p: p == (72, 91), "Tab did not advance to the on-screen Y field")
        replay.receipts["committed-xy"] = [72, 91]
        replay.shot("02-xy-committed", WIDE)

        replay.key("Escape")
        replay.key("Meta+z")
        until(xy, lambda p: p == (72, 80), "first Undo should undo only Y")
        replay.key("Meta+z")
        until(xy, lambda p: p == (58, 80), "second Undo should restore X")
        replay.receipts["undone-xy"] = [58, 80]

        replay.resize(narrow)
        initial = replay.ui()["ids"]["2000"]["box"]
        assert initial == [591, 52, 221, 640], initial
        replay.shot("03-before-scroll", narrow)
        replay.move(735, 566)
        replay.input("mouse", "wheel", "--dy", "360")
        time.sleep(.18)
        replay.shot("04-after-scroll", narrow)
        assert (out / "03-before-scroll.png").read_bytes() != (out / "04-after-scroll.png").read_bytes()
        assert xy() == (58, 80) and replay.ui()["ids"]["2000"]["box"] == initial
        replay.receipts["narrow-pane"] = initial
    finally:
        replay.close()

    print("Find selection, X commit + Tab to Y, two Undo transactions, narrow scroll PASS")


if __name__ == "__main__":
    main()
