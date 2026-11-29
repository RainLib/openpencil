#!/usr/bin/env python3
"""Check real run settings, editable design ancestry, and disk round trips."""

import argparse
import hashlib
import json
from pathlib import Path
import shutil
from urllib.parse import urljoin
from urllib.request import urlopen

from probe import r88
from sequential_exploration_replay import (
    CHILD, CREATIVE, EXPLORE, LAYOUT, OFF, PARENT, PROBE, SEARCH, STYLE, WHOLE,
)
from sequential_model_fixture import AZURE, BRIEF, EMBER, find_named, lineage_from_prompt


WIDE = {"w": 1280, "h": 1130, "dpr": 2, "scale": 1, "dark": True}
MODES = {"layout": LAYOUT, "style": STYLE, "creative": CREATIVE}
EMBER_OVERRIDE = {"provider": "codex-cli", "builtinProviderId": EMBER, "model": EMBER}
MAX_SLOTS = "ABCDEF"


def node_map(nodes):
    for node in nodes:
        yield node["id"], node
        yield from node_map(node.get("children") or [])


def designs(document, committed):
    nodes = dict(node_map(document.get("children", [])))
    for page in document.get("pages") or []:
        nodes.update(node_map(page.get("children", [])))
    return {slot: design([nodes[ident] for ident in roots]) for slot, roots in committed.items()}


def design(roots):
    section = find_named(roots, "Library Overview")
    title = find_named(roots, "Title")
    assert section and title, roots
    return {"title": title["content"], "titleId": title["id"], "gap": section["gap"],
            "fill": section["fill"][0]["color"]}


class LineageReplay(r88.TeamReplay):
    def send_case(self, case):
        self.key("Escape")
        self.absent(PARENT)
        self.actual_ime(f"{case}-composer")
        self.input("type", "--input", f"{BRIEF}. R269-{case}")
        self.key("Enter")
        r88.until(lambda: self.turn(case), bool, f"{case}: browser did not send a real request")

    def turn(self, case):
        return self.js(f"""(() => {{
          const entry = r14.turns.find(turn => turn.user.endsWith('R269-{case}'));
          return entry ? {{...entry, frames:entry.frames.filter(frame=>!frame.teamControl)}} : null;
        }})()""")

    def team(self, case):
        return [row["team"] for row in self.turn(case)["frames"]
                if row.get("team", {}).get("kind") == "whole_design_variants"]

    def extra(self, count, mode, labels=False):
        self.open_run()
        self.open_explore()
        if labels:
            options = [self.option(OFF + index) for index in range(6)]
            assert [entry["label"] for entry in options] == ["Off", "1", "2", "3", "4", "5"]
            assert all(entry["disabled"] is None for entry in options), options
            assert [entry["label"] for entry in options if entry["selected"] == "true"] == ["Off"]
            self.shot("01-explore-off-and-five-additions", WIDE)
            self.key("ArrowDown")
            self.focus(OFF + 1, "one-extra-keyboard-focus")
            self.key("Enter")
        else:
            self.click_id(OFF + count)
        self.absent(CHILD)
        assert self.option(EXPLORE)["label"].endswith(str(count))
        ident = MODES[mode]
        self.live_row(ident)
        self.focus_button(ident)
        self.key("Enter")
        states = r88.until(lambda: {name: self.option(row) for name, row in MODES.items()},
                           lambda rows: rows[mode]["pressed"] == "true", f"select {mode}")
        assert [name for name, row in states.items() if row["pressed"] == "true"] == [mode]
        assert all(row['disabled'] is None for row in states.values())
        return states

    def choose_ember(self, index):
        ident = 43040 + index
        self.live_row(ident)
        self.click_id(ident)
        self.live_row(SEARCH)
        self.input("type", "--input", EMBER)
        self.key("ArrowDown")
        self.focus(44002, f"ember-keyboard-focus-slot-{index}")
        self.key("Enter")
        self.absent(CHILD)
        assert EMBER in self.option(ident)["label"]

    def finish(self, case, count, *, mode=None, override_slots=(), stopped=(), failed=()):
        turn = r88.until(lambda: self.turn(case), lambda row: row and row["idle"],
                         f"{case}: browser stream did not settle", 40)
        assert turn["status"] == 200 and turn["count"] == count, turn
        assert turn["route"] == ("sequentialVariants" if mode else "variants"), turn
        assert turn.get("mode") == mode and turn["model"] == f"builtin:{AZURE}:{AZURE}", turn
        overrides = [EMBER_OVERRIDE if slot in override_slots else None for slot in range(count)]
        wire_models = turn.get("models", [])
        padded = wire_models + [None] * (count - len(wire_models))
        assert padded == overrides, (wire_models, overrides)
        team = self.team(case)
        admitted = [t["member"]["index"] for t in team if t["phase"] == "queued"]
        started = [t["member"]["index"] for t in team if t["phase"] == "started"]
        settled = {t["member"]["index"]: t["outcome"] for t in team if t["phase"] == "finished"}
        results = {MAX_SLOTS[t["member"]["index"]]: t["nodeIds"] for t in team if t["phase"] == "committed"}
        good = [i for i in range(count) if i not in [*stopped, *failed]]
        assert admitted == list(range(count)) and sorted(started) == admitted, team
        assert set(results) == {MAX_SLOTS[i] for i in good}, team
        assert settled == {i: "stopped" if i in stopped else "failed" if i in failed else "completed"
                           for i in admitted}, team
        if mode:
            assert started == admitted, team
            edges = [(t["member"]["index"], t["phase"]) for t in team]
            assert all(edges.index((i - 1, "finished")) < edges.index((i, "started"))
                       for i in started[1:]), edges
        self.committed[case] = results
        evidence = designs(self.document(), results)
        assert len({layer["titleId"] for layer in evidence.values()}) == len(evidence)
        self.report["runs"][case] = {"route": turn["route"], "mode": mode, "count": count,
                                     "models": wire_models, "started": started, "outcomes": settled,
                                     "roots": results, "designs": evidence}
        print(f"{case}: {len(results)}/{count} real roots", flush=True)
        return evidence

    def assert_lineage(self, case, slot, prior, mode, origin, previous, expected_phases=None):
        rows = [r for r in self.report["requests"] if r["case"] == case and r["slot"] == slot]
        if expected_phases is None:
            expected_phases = ["planner", "generator"]
        assert [row["phase"] for row in rows] == expected_phases, rows
        assert all(row["mode"] == mode and row["predecessor"] == prior and row["model"] == origin
                   and row["previous"]["title"] == previous["title"]
                   and row["previous"]["gap"] == previous["gap"]
                   and row["previous"]["fill"] == previous["fill"] for row in rows), rows

    def stop_active(self, trace):
        case = "skip"
        trace.hold(case, "B")
        self.extra(2, "layout")
        self.send_case(case)
        try:
            r88.until(lambda: trace.starts(case), lambda rows: any(
                row["phase"] == "generator" and row["slot"] == "B" for row in rows),
                "did not reach B's real loopback edit call")
            member = next(t for t in self.team(case)
                          if t["phase"] == "queued" and t["member"]["index"] == 1)
            stop_label = f'Stop · {member["assignment"]["name"]}'
            if self.control(lambda row: row["id"] == r88.JUMP):
                self.click_id(r88.JUMP)
            stop = r88.until(lambda: self.control(lambda row: row["name"] == stop_label),
                             bool, "active B's own Stop is not visible")
            self.click_id(stop["id"])
            stopped = r88.until(lambda: self.js("r14.stops.at(-1) || null"),
                                lambda receipt: receipt and receipt["status"] == 202,
                                "the browser Stop did not receive HTTP 202")
            assert stopped == {"member": member["member"], "status": 202}, stopped
            self.report["liveStop"] = stopped
            r88.until(trace.snapshot, lambda result: any(row["event"] == "peer-closed"
                       and row["case"] == case for row in result["events"]), "B still has a live socket")
        finally:
            trace.release(case)
        boards = self.finish(case, 3, mode="layout", override_slots=(1,), stopped=(1,))
        assert boards["A"]["title"] == boards["C"]["title"]
        self.assert_lineage(case, "B", "A", "layout", EMBER, boards["A"])
        self.assert_lineage(case, "C", "A", "layout", AZURE, boards["A"])

    def parallel(self, count, trace, already_open=False):
        case = "five" if count == 5 else "six"
        if not already_open:
            self.open_run()
        count_id = 43010 + count
        self.focus_button(count_id)
        self.key("Enter")
        r88.until(lambda: self.option(count_id), lambda row: row and row["pressed"] == "true",
                  f"parallel {count} did not select")
        assert self.option(EXPLORE)["label"].endswith("Off")
        self.choose_ember(count - 1)
        self.shot(f"04-parallel-{count}-separate-models", WIDE)
        trace.hold(case, *MAX_SLOTS[:count])
        self.send_case(case)
        try:
            r88.until(trace.snapshot, lambda result: result["peak"].get(case, 0) == count,
                      f"all {count} real providers did not run together", 15)
        finally:
            trace.release(case)
        boards = self.finish(case, count, override_slots=(1, 4) if count == 5 else (1, 4, 5))
        assert all("predecessor" not in row for row in self.report["requests"] if row["case"] == case)
        at = trace.starts(case)
        assert {row["slot"] for row in at} == set(MAX_SLOTS[:count])
        assert {row["slot"] for row in at if row["model"] == EMBER} == (set("BE") if count == 5 else set("BEF"))
        assert len({board["title"] for board in boards.values()}) == count

    def save_and_reopen(self, work):
        with urlopen(self.url + "api/mcp/document", timeout=5) as served:
            live = json.load(served)
        expected = {case: designs(live["document"], roots) for case, roots in self.committed.items()}
        assert expected == {case: run["designs"] for case, run in self.report["runs"].items()}
        r88.until(lambda: self.js("r14.pulls.at(-1) || null"),
                  lambda row: row and row["version"] == live["version"], "live results did not sync into the browser")
        self.keyboard_file_save()
        save = r88.until(lambda: self.js("r14.saves.at(-1) || null"), bool, "real File Save did not leave a receipt")
        assert (save["status"], save["baseVersion"], save["version"]) == (200, live["version"], live["version"] + 1), save
        saved = json.loads(work.read_text())
        assert expected == {case: designs(saved, roots) for case, roots in self.committed.items()}
        self.report["save"] = {k: save[k] for k in ("status", "baseVersion", "version")}
        self.chrome.stdin.close()
        assert self.chrome.wait(timeout=10) == 0
        self.chrome = None
        copy = self.output / "reopened.op"
        shutil.copyfile(work, copy)
        cold = self.launch("r269-cold", copy)
        assert expected == {case: designs(cold, roots) for case, roots in self.committed.items()}
        self.report["reopenedVariants"] = sum(map(len, expected.values()))

    def scenarios(self, work, trace):
        self.launch("r269", work)
        self.js("(localStorage.setItem('openpencil-rust-web-settings::anon',"
                "'{\"version\":1,\"locale\":\"en-US\"}'),true)")
        self.input("goto", "--url", self.url)
        r88.until(lambda: self.js("performance.getEntriesByType('resource').some(e => e.name.includes('/api/ai/models'))"),
                  bool, "did not load the real daemon model catalog")
        self.resize(WIDE)
        assert self.js(PROBE)
        self.report["modes"] = {}
        self.report["modes"]["layout"] = self.extra(1, "layout", labels=True)
        self.choose_ember(1)
        self.shot("02-layout-with-two-models", WIDE)
        self.send_case("layout")
        boards = self.finish("layout", 2, mode="layout", override_slots=(1,))
        assert boards["A"]["title"] == boards["B"]["title"] == "Azure Library layout A", boards
        assert (boards["A"]["gap"], boards["B"]["gap"]) == (12, 38)
        assert boards["A"]["fill"] == boards["B"]["fill"]
        self.assert_lineage("layout", "B", "A", "layout", EMBER, boards["A"])

        self.report["modes"]["style"] = self.extra(1, "style")
        self.send_case("style")
        boards = self.finish("style", 2, mode="style", override_slots=(1,))
        assert boards["A"]["title"] == boards["B"]["title"] == "Azure Library style A", boards
        assert boards["A"]["gap"] == boards["B"]["gap"]
        assert boards["A"]["fill"] != boards["B"]["fill"] and boards["B"]["fill"].upper() == "#E18966"
        self.assert_lineage("style", "B", "A", "style", EMBER, boards["A"])

        self.resize(r88.SIZE)
        self.report["modes"]["creative"] = self.extra(5, "creative")
        self.shot("03-creative-five-more-narrow", r88.SIZE)
        self.send_case("creative")
        boards = self.finish("creative", 6, mode="creative", override_slots=(1,))
        for prev, current in zip(MAX_SLOTS, MAX_SLOTS[1:]):
            self.assert_lineage("creative", current, prev, "creative", EMBER if current == "B" else AZURE, boards[prev])
            assert boards[current]["title"] == f'{boards[prev]["title"]} → exhibit {current}'

        self.resize(WIDE)
        self.stop_active(trace)
        self.extra(2, "layout")
        self.send_case("failed")
        boards = self.finish("failed", 3, mode="layout", override_slots=(1,), failed=(1,))
        self.assert_lineage("failed", "B", "A", "layout", EMBER, boards["A"], ["planner", "generator", "generator"])
        self.assert_lineage("failed", "C", "A", "layout", AZURE, boards["A"])
        assert boards["A"]["title"] == boards["C"]["title"]

        self.open_run()
        self.click_id(WHOLE)
        r88.until(lambda: self.option(WHOLE), lambda row: row and row["pressed"] == "true",
                  "separate versions did not switch from serial")
        assert all(self.option(43010 + n)["disabled"] is None for n in range(1, 7))
        self.parallel(5, trace, already_open=True)
        self.parallel(6, trace)

        peak = trace.snapshot()["peak"]
        assert peak == {"layout": 1, "style": 1, "creative": 1, "skip": 1, "failed": 1, "five": 5, "six": 6}, peak
        self.report["peakProviderCalls"] = peak
        wasm = self.args.bundle / "op_host_web_bg.wasm"
        sha = hashlib.sha256(wasm.read_bytes()).hexdigest()
        assert sha == self.editor_sha, "candidate bundle changed during the browser replay"
        with urlopen(urljoin(self.url, "/pkg/op_host_web_bg.wasm"), timeout=12) as served:
            assert hashlib.sha256(served.read()).hexdigest() == sha
        self.report["editorSha256"] = sha
        self.report["viewports"] = [WIDE, r88.SIZE]
        self.save_and_reopen(work)

    def run(self):
        work = self.output / "fixture.op"
        shutil.copyfile(r88.ROOT / "docs/testing/fixtures/goodies-shader-shape.op", work)
        self.editor_sha = hashlib.sha256((self.args.bundle / "op_host_web_bg.wasm").read_bytes()).hexdigest()
        self.report = {"requests": [], "runs": {}}
        self.committed = {}

        def observe(case, slot, model, phase, prompt):
            row = {"case": case, "slot": slot, "model": model, "phase": phase}
            lineage = lineage_from_prompt(prompt)
            if lineage:
                _, prior, mode, roots = lineage
                row.update(predecessor=prior, mode=mode, previous=design(roots))
            self.report["requests"].append(row)

        with r88.local_models(observe=observe) as (trace, configs):
            config = self.output / "r269-config"
            config.mkdir(exist_ok=True)
            (config / "settings.json").write_text(json.dumps({
                "version": 1, "locale": "en-US", "theme": "dark", "builtin_agents": configs,
            }))
            try:
                self.scenarios(work, trace)
                report = self.output / "lineage.json"
                report.write_text(json.dumps(self.report, ensure_ascii=False, indent=2) + "\n")
            finally:
                (self.output / "debug-providers.json").write_text(json.dumps(trace.snapshot(), indent=2) + "\n")
                (self.output / "debug-run.json").write_text(json.dumps(self.report, indent=2) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("daemon", "bundle", "out"):
        parser.add_argument(f"--{arg}", type=Path, required=True)
    parser.set_defaults(headless=True, before=False)
    replay = LineageReplay(parser.parse_args())
    try:
        replay.run()
    finally:
        replay.close()
    print("R269 verified actual ancestry, iteration strategies, concurrent generation, Stop and cold reopen")
