#!/usr/bin/env python3
"""Measure conversation routing on the real R88 loopback team workflow."""

import argparse
import hashlib
import importlib.util
import json
from pathlib import Path
from urllib.parse import urljoin
from urllib.request import urlopen


spec = importlib.util.spec_from_file_location(
    "r88_team", Path(__file__).resolve().parents[1] / "r88-agent-team" / "replay.py"
)
r88 = importlib.util.module_from_spec(spec)
spec.loader.exec_module(r88)


class ConversationProbe(r88.TeamReplay):
    def finished(self, case, route, count, committed, stopped=()):
        result = super().finished(case, route, count, committed, stopped)
        if case != "serial":
            return result
        self.click_id(r88.JUMP)
        self.shot("completed-versions-chat", r88.SIZE)
        frames = self.turn(case)["frames"]
        root_events = [f["team"] for f in frames
                       if f.get("team", {}).get("kind") == "whole_design_variants"]
        roster = [event for event in root_events if event["phase"] == "queued"]
        assert len(roster) == 2
        thinking = [frame for frame in frames if isinstance(frame.get("thinking"), str)]
        assert thinking
        labels = [frame["thinking"].strip() for frame in thinking]
        scoped = [frame for frame in thinking if "member" in frame or "team" in frame]
        assert not scoped, "this is the current flat-narration baseline"
        excerpts = {}
        for row in roster:
            name = row["assignment"]["name"]
            named = [line.splitlines()[0][:185] for line in labels
                     if line.startswith(f"• {name} ·")]
            assert named, f"must observe named narration for {name}"
            excerpts[name] = [named[0], named[-1]]
        nodes = self.js(f"""[...document.querySelector('[data-op-a11y-id="{r88.CHAT}"]')
          .querySelectorAll('button,[role="combobox"],[role="menu"]')].map(e=>({{
            name:e.ariaLabel, popup:e.getAttribute('aria-haspopup'),
            expanded:e.getAttribute('aria-expanded'), role:e.getAttribute('role')
          }}))""")
        assert not any(node["popup"] in ("menu", "listbox", "true")
                       and any(row["assignment"]["name"] in (node["name"] or "") for row in roster)
                       for node in nodes)
        editor_sha = hashlib.sha256((self.args.bundle / "op_host_web_bg.wasm").read_bytes()).hexdigest()
        with urlopen(urljoin(self.url, "/pkg/op_host_web_bg.wasm"), timeout=8) as served:
            assert hashlib.sha256(served.read()).hexdigest() == editor_sha
        self.receipts["r268"] = {
            "editorSha256": editor_sha,
            "members": [{"index": row["member"]["index"], "name": row["assignment"]["name"],
                         "model": row["assignment"]["model"]} for row in roster],
            "lifecycleReceipts": len(root_events), "thinkingFrames": len(thinking),
            "typedThinkingFrames": len(scoped), "visibleNamedProgress": excerpts,
            "chatControls": nodes, "liveDesigns": r88.markers(self.document()),
        }
        return result


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    for arg in ("daemon", "bundle", "out"):
        cli.add_argument(f"--{arg}", type=Path, required=True)
    cli.set_defaults(headless=True, before=False)
    probe = ConversationProbe(cli.parse_args())
    try:
        probe.run()
        (probe.output / "conversation-baseline.json").write_text(
            json.dumps(probe.receipts["r268"], indent=2) + "\n"
        )
    finally:
        probe.close()
    print("R268 real team run retained plain narration and distinct committed results")
