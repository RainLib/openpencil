#!/usr/bin/env python3
"""Measure whether real sequential requests use the last authored version."""

import argparse
import hashlib
import importlib.util
import json
from pathlib import Path
import shutil
from urllib.parse import urljoin
from urllib.request import urlopen


spec = importlib.util.spec_from_file_location(
    "r88_team", Path(__file__).resolve().parents[1] / "r88-agent-team" / "replay.py"
)
r88 = importlib.util.module_from_spec(spec)
spec.loader.exec_module(r88)

from sequential_exploration_replay import EXPLORE, WHOLE


class LineageProbe(r88.TeamReplay):
    def probe(self):
        work = self.output / "fixture.op"
        shutil.copyfile(r88.ROOT / "docs/testing/fixtures/goodies-shader-shape.op", work)
        observed = []
        previous_title = "Azure Library serial A"

        def observe(case, slot, model, phase, prompt):
            observed.append({"case": case, "slot": slot, "model": model, "phase": phase,
                             "usesPreviousTitle": previous_title in prompt,
                             "independentDirectionScope": "ONE independent design direction" in prompt})

        with r88.local_models(observe=observe) as (trace, configs):
            config = self.output / "r269-config"
            config.mkdir(exist_ok=True)
            (config / "settings.json").write_text(json.dumps({
                "version": 1, "locale": "en-US", "theme": "dark", "builtin_agents": configs,
            }))
            self.launch("r269", work)
            self.js("(localStorage.setItem('openpencil-rust-web-settings::anon',"
                    "'{\"version\":1,\"locale\":\"en-US\"}'),true)")
            self.input("goto", "--url", self.url)
            r88.until(lambda: self.js("performance.getEntriesByType('resource').some(e => e.name.includes('/api/ai/models'))"),
                      bool, "expected the daemon model catalog")
            self.resize(r88.SIZE)
            assert self.js(r88.PROBE)
            self.open_run()
            self.choose_count(r88.TWO)
            self.click_id(r88.SLOT_B)
            self.live_row(r88.SEARCH)
            self.input("type", "--input", r88.EMBER)
            self.key("ArrowDown")
            self.focus(44002, "second-model-before-lineage-probe")
            self.key("Enter")
            self.absent(r88.CHILD)
            self.send_case("serial")
            self.finished("serial", "sequentialVariants", 2, [0, 1])
            designs = r88.markers(self.document())
            assert designs == [previous_title, "Ember Library serial B"], designs
            assert trace.snapshot()["peak"]["serial"] == 1
            assert {(r["slot"], r["phase"]) for r in observed} == {
                ("A", "planner"), ("A", "generator"), ("B", "planner"), ("B", "generator")
            }
            assert all(not row["usesPreviousTitle"] and row["independentDirectionScope"]
                       for row in observed if row["slot"] == "B"), observed

            self.open_run()
            self.click_id(WHOLE)
            self.update("whole-design-cap", lambda u:
                        u["ids"].get(str(EXPLORE), {}).get("name", "").endswith("Off")
                        and u["ids"].get(str(WHOLE), {}).get("pressed") == "true")
            counts = {n: self.option(43010 + n)["disabled"] != "true" for n in range(2, 7)}
            assert counts == {2: True, 3: True, 4: True, 5: False, 6: False}, counts
            self.shot("whole-design-slots-5-and-6-disabled", r88.SIZE)

        sha = hashlib.sha256((self.args.bundle / "op_host_web_bg.wasm").read_bytes()).hexdigest()
        with urlopen(urljoin(self.url, "/pkg/op_host_web_bg.wasm"), timeout=8) as served:
            assert hashlib.sha256(served.read()).hexdigest() == sha
        return {"editorSha256": sha, "committed": designs, "providerPeak": 1,
                "requests": observed, "wholeDesignSlotEnabled": counts}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("daemon", "bundle", "out"):
        parser.add_argument(f"--{arg}", type=Path, required=True)
    parser.set_defaults(headless=True, before=False)
    probe = LineageProbe(parser.parse_args())
    try:
        result = probe.probe()
        (probe.output / "lineage-baseline.json").write_text(json.dumps(result, indent=2) + "\n")
    finally:
        probe.close()
    print("R269 confirms independent sequential prompts and a four-version whole-design cap")
