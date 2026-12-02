#!/usr/bin/env python3
"""Observe anonymous Pen setup controls without sending a brief or signing in."""

import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from goodies_asset_center_replay import until
from layer_copy_png_reference import ORIGIN, Scratch


def run(out):
    page = Scratch(out, dpr=1)
    try:
        page.address = until(lambda: page.js("""location.origin === 'https://app.pen.dev' &&
          [...document.querySelectorAll('button')].some(e => e.textContent.trim() === 'Sign In') && location.href"""),
                             bool, "signed-out Pen editor", 25)
        assert page.address.startswith(ORIGIN + "/?d=")
        page.call("offline")
        until(lambda: page.js("!navigator.onLine"), bool, "private browser did not go offline")
        page.click(page.point("button", "Run settings (1 agent"))
        dialog = "[role=dialog]"
        text = lambda: page.js("document.querySelector('[role=dialog]')?.innerText")
        initial = until(text, lambda v: v and "Parallel agents" in v, "Run settings did not open")
        page.click(page.point(dialog + " button", "2"))
        page.click(page.point(dialog + " button", "Build separate versions"))
        versions = until(text, lambda v: v and "Reset to main model" in v, "version rows did not appear")
        page.snapshot("pen-public-versions")
        page.click(page.point(dialog + " button", "Divide and conquer"))
        split = until(text, lambda v: v and "Reset to main model" not in v, "version rows did not hide")
        report = {"signedOut": True, "generationAttempted": False, "interactionOffline": True,
                  "viewportCss": [1298, 1029], "dpr": 1,
                  "open": initial.splitlines(), "versions": versions.splitlines(), "split": split.splitlines()}
        (out / "pen-public.json").write_text(json.dumps(report, indent=2) + "\n")
    finally:
        page.browser.stdin.close()
        page.browser.wait(timeout=10)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--out", type=Path, required=True)
    run(cli.parse_args().out)
    print("Pen signed-out Run settings comparison passed without a run")
