#!/usr/bin/env python3
"""Check finished Play against a real local file-bound daemon."""
import argparse
import hashlib
import json
import time
import urllib.request
from pathlib import Path

from replay import Replay, carry_slide


def request(url, route):
    with urllib.request.urlopen(url.rstrip("/") + route, timeout=4) as response:
        return json.load(response)


def until(predicate):
    deadline = time.monotonic() + 8
    while time.monotonic() < deadline:
        result = predicate()
        if result:
            return result
        time.sleep(0.12)
    raise AssertionError("file-bound state did not settle")


def editor_control(deck, ident):
    bounds = deck.eval(f"""
        document.querySelector('[data-op-a11y-id="{ident}"]')
            ?.dataset.opBounds?.split(',').map(Number) ?? null
    """)
    return ((bounds[0] + bounds[2]) / 2, (bounds[1] + bounds[3]) / 2) if bounds else None


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("url")
    cli.add_argument("copy", type=Path)
    cli.add_argument("output", type=Path)
    cli.add_argument("--reopened", action="store_true", help="run after restarting on the saved copy")
    args = cli.parse_args()
    if not args.url.startswith("http://127.0.0.1:"):
        cli.error("this replay requires a local file-bound daemon")
    args.output.mkdir(parents=True, exist_ok=True)

    assert request(args.url, "/api/mcp/server")["fileBound"]
    original = args.copy.read_bytes()
    observations = {}

    def state():
        data = request(args.url, "/api/mcp/document")
        assert data["scenario"] == "slides", data
        assert data["document"]["pages"][0]["children"][0]["id"] == "board-1", data
        return data

    def wait_page(index):
        def settle():
            data = state()
            return data if data["activePageIndex"] == index else None

        return until(settle)

    deck = Replay(args.url.rstrip("/") + "/pkg/presentation.html", args.output, "deck")
    try:
        deck.start(load=False)
        boot_page = 1 if args.reopened else 0
        observations["boot"] = wait_page(boot_page)

        def layer_tab_visible():
            deck.tick()
            return "Layers" in deck.eval("r6.inspect().controls")

        until(layer_tab_visible)
        if not args.reopened:
            deck.click(272, 77)  # Layers
            for i in range(2):
                deck.click(70, 180)
                observations[f"cycle_{i+1}_away"] = wait_page(1)
                deck.click(70, 148)
                observations[f"cycle_{i+1}_back"] = wait_page(0)
        else:
            deck.click(70, 148)
            observations["main_page"] = wait_page(0)
        deck.click(300, 77)  # Slides
        for i in range(2):
            deck.click(1264, 26)
            carry_slide(deck, f"bound-session-{i+1}-first", "ffffff")
            deck.key("ArrowRight")
            carry_slide(deck, f"bound-session-{i+1}-second", "28375e")
            deck.key("Escape")

        observed = state()
        observations["after_play"] = observed
        assert observed["activePageIndex"] == 0
        assert observed["version"] == observations["boot"]["version"]
        assert observed["document"] == observations["boot"]["document"]
        assert args.copy.read_bytes() == original

        if not args.reopened:
            deck.click(272, 77)
            deck.click(70, 180)
            observations["before_save"] = wait_page(1)
            trigger = editor_control(deck, 43540)
            deck.click(*(trigger or (28, 26)))
            deck.record("file-menu-before-save")
            deck.click(*(until(lambda: editor_control(deck, 43564)) if trigger else (69, 192)))
            saved = until(lambda: args.copy.read_bytes() if args.copy.read_bytes() != original else None)
            meta = json.loads(saved)["editorMeta"]
            assert meta["activePageIndex"] == 1 and meta["scenario"] == "slides", meta
            observations["saved_sha256"] = hashlib.sha256(saved).hexdigest()
        deck.finish()
    finally:
        deck.close()
        filename = "bound-reopened.json" if args.reopened else "bound-saved.json"
        (args.output / filename).write_text(json.dumps(observations, indent=2) + "\n")


if __name__ == "__main__":
    main()
