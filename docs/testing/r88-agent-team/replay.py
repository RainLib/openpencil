#!/usr/bin/env python3
"""R88 with real CanvasKit input, HTTP team receipts and deterministic loopback models."""

import argparse
import json
from pathlib import Path
import shutil
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from goodies_asset_center_replay import ROOT, until
from sequential_exploration_replay import CHILD, PROBE, SEARCH, SLOT_B, THREE, TWO, SequentialReplay, markers
from sequential_model_fixture import EMBER, local_models


SIZE = {"w": 820, "h": 640, "dpr": 2, "scale": 1, "dark": True}
CHAT = "7000"
JUMP = str(0x000B_0000_0000_0000)


class TeamReplay(SequentialReplay):
    def controls(self):
        return self.js(f"""(() => {{
          const holder = document.querySelector('[data-op-a11y-id="{CHAT}"]');
          return [...(holder?.querySelectorAll('button') || [])].map(e => ({{
            id:e.dataset.opA11yId, name:e.ariaLabel, expanded:e.getAttribute('aria-expanded'),
            detail:e.getAttribute('aria-description'), bounds:e.dataset.opBounds,
          }}));
        }})()""")

    def control(self, predicate):
        return next((row for row in self.controls() if predicate(row)), None)

    def focus_button(self, ident):
        # Place DOM focus, then use real CDP key events for activation and Tab.
        assert self.js(f"""(() => {{
          const e = document.querySelector('[data-op-a11y-id="{ident}"]');
          e.focus(); return document.activeElement === e;
        }})()""")

    def scroll_to_top(self):
        x, y, w, h = self.box(CHAT)
        self.move(x + w / 2, y + min(210, h / 2))
        self.input("mouse", "wheel", "--delta", "-4000")

    def run(self):
        work = self.output / "fixture.op"
        shutil.copyfile(ROOT / "docs/testing/fixtures/goodies-shader-shape.op", work)
        with local_models() as (trace, configs):
            config = self.output / "r88-config"
            config.mkdir()
            (config / "settings.json").write_text(json.dumps({
                "version": 1, "locale": "en-US", "theme": "dark", "builtin_agents": configs,
            }))
            try:
                self.scenario(work, trace)
            finally:
                (self.output / "providers.json").write_text(json.dumps(trace.snapshot(), indent=2) + "\n")

    def scenario(self, work, trace):
        self.launch("r88", work)
        self.js("(localStorage.setItem('openpencil-rust-web-settings::anon',"
                "'{\"version\":1,\"locale\":\"en-US\"}'),true)")
        self.input("goto", "--url", self.url)
        until(lambda: self.js("performance.getEntriesByType('resource').some(e => e.name.includes('/api/ai/models'))"),
              bool, "expected the real daemon catalog")
        self.resize(SIZE)
        assert self.js(PROBE)
        self.absent(JUMP)
        self.open_run()
        self.choose_count(TWO)
        self.click_id(SLOT_B)
        self.live_row(SEARCH)
        self.actual_ime("model-search-focus")
        self.input("type", "--input", EMBER)
        self.key("ArrowDown")
        self.focus(44002, "second-model-focus")
        self.key("Enter")
        self.absent(CHILD)
        assert EMBER in self.option(SLOT_B)["label"]
        self.send_case("serial")
        self.finished("serial", "sequentialVariants", 2, [0, 1])
        self.open_run()
        self.choose_count(THREE)
        trace.hold("queued", "A")
        self.send_case("queued")
        queued = until(lambda: [frame["team"] for frame in self.turn("queued")["frames"]
                                if frame.get("team", {}).get("kind") == "whole_design_variants"
                                and frame["team"]["phase"] == "queued"],
                       lambda rows: len(rows) == 3, "three real admissions")
        until(lambda: trace.starts("queued"), lambda rows: any(r["phase"] == "generator" for r in rows),
              "held A did not reach the loopback generator")
        assert {r["slot"] for r in trace.starts("queued")} == {"A"}
        b = queued[1]
        name = b["assignment"]["name"]
        stop_label = f"Stop · {name}"
        if not self.args.before:
            self.live_row(JUMP)
        self.scroll_to_top()
        self.shot("01-scrolled-before-latest-team", SIZE)
        self.receipts["held-run-admission"] = queued
        if self.args.before:
            # No semantic roster or viewport-fixed return from the archived release.
            assert self.node(JUMP) is None and not self.controls()
            self.receipts["baseline"] = {"jump": None, "semanticTeamControls": self.controls()}
            trace.release("queued")
            self.finished("queued", "sequentialVariants", 3, [0, 1, 2])
            return

        button = self.control(lambda row: row["id"] == JUMP)
        assert button["name"] == "Jump to latest agent team"
        assert not self.control(lambda row: row["name"] == stop_label), "B should start out of view"
        self.click_id(JUMP)  # Painted button, not a DOM click.
        stop = until(lambda: self.control(lambda row: row["name"] == stop_label),
                     bool, "pointer jump did not reach the latest B")
        header_id = str(int(stop["id"]) & ~1)
        self.scroll_to_top()
        until(lambda: self.control(lambda row: row["id"] == stop["id"]), lambda row: row is None,
              "manual wheel did not leave the latest roster")
        self.focus_button(JUMP)
        self.key("Enter")
        until(lambda: self.control(lambda row: row["id"] == stop["id"]), bool,
              "keyboard jump did not find the same latest member")
        self.shot("02-jump-restores-latest-team", SIZE)

        self.focus_button(header_id)
        self.key("Enter")
        expanded = until(lambda: self.control(lambda row: row["id"] == header_id),
                         lambda row: row and row["expanded"] == "true", "B's real record did not expand")
        assert b["assignment"]["model"] in expanded["detail"], expanded
        assert b["member"]["sessionId"] in expanded["detail"], expanded
        self.key("Tab")
        until(self.ui, lambda u: u["focusId"] == stop["id"], "Tab did not go to B's own Stop")
        self.key("Enter")
        request = until(lambda: self.js("r14.stops.at(-1) || null"),
                        lambda r: r and r["status"] == 202, "no accepted HTTP request for B's Stop")
        assert request == {"member": b["member"], "status": 202}, request
        assert {r["slot"] for r in trace.starts("queued")} == {"A"}
        self.receipts["accepted-stop-before-a-release"] = request
        # Sequential scheduling acknowledges a queued stop immediately,
        # then emits that member's terminal record when its slot is reached.
        # Keep A held through the HTTP/UI proof, not through B's settlement.
        trace.release("queued")
        until(lambda: [frame["team"] for frame in self.turn("queued")["frames"] if frame.get("team", {}).get("member") == b["member"]],
              lambda rows: any(r["phase"] == "finished" and r["outcome"] == "stopped" for r in rows),
              "B did not produce a terminal Stopped receipt")
        until(self.ui, lambda u: u["focusId"] == header_id and stop["id"] not in u["ids"],
              "removed Stop did not restore focus to B's record")
        self.receipts["member-navigation"] = {"jump": button, "expanded": expanded, "stop": request}
        self.shot("03-stopped-member-retains-focus", SIZE)
        self.finished("queued", "sequentialVariants", 3, [0, 2], [1])
        assert {r["slot"] for r in trace.starts("queued")} == {"A", "C"}
        document = self.document()
        expected = ["Azure Library queued A", "Azure Library queued C", "Azure Library serial A", "Ember Library serial B"]
        assert markers(document) == expected
        self.receipts["live-designs"] = expected


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--daemon", type=Path, required=True)
    cli.add_argument("--bundle", type=Path, required=True)
    cli.add_argument("--out", type=Path, required=True)
    cli.add_argument("--before", action="store_true", help="Assert absence on the unmodified release bundle")
    cli.set_defaults(headless=True)
    run = TeamReplay(cli.parse_args())
    try:
        run.run()
    finally:
        run.close()
    print("R88 baseline reproduced" if run.args.before else "R88 real roster navigation and per-member Stop passed")
