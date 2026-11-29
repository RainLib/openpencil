#!/usr/bin/env python3
"""Check separate agent conversations using real Chat input and two loopback models."""

import argparse
import hashlib
import json
from pathlib import Path
from urllib.parse import urljoin
from urllib.request import urlopen

from probe import r88
from sequential_exploration_replay import EXPLORE, WHOLE


SELECTOR = str(int(r88.JUMP) | 4)
WIDE = {"w": 1280, "h": 1130, "dpr": 2, "scale": 1, "dark": True}


class ConversationReplay(r88.TeamReplay):
    def roster(self, case):
        turn = self.turn(case)
        return [frame["team"] for frame in turn["frames"]
                if frame.get("team", {}).get("kind") == "whole_design_variants"
                and frame["team"]["phase"] == "queued"]

    def selector(self, selected):
        state = r88.until(self.ui, lambda u:
                          u["ids"].get(SELECTOR, {}).get("name") == f"Agent conversations · {selected}"
                          and u["ids"][SELECTOR]["expanded"] == "false",
                          f"selector did not close on {selected}")
        return state["ids"][SELECTOR]

    def options(self):
        return self.js(f"""[...document.querySelector('[data-op-a11y-id="{r88.CHAT}"]')
          .querySelectorAll('[role="menu"] > [role="menuitemradio"]')].map(e => ({{
             id:e.dataset.opA11yId, name:e.ariaLabel, checked:e.getAttribute('aria-checked')
          }}))""")

    def notes(self):
        return self.js(f"""[...document.querySelector('[data-op-a11y-id="{r88.CHAT}"]')
          .querySelectorAll('[role="note"]')].map(e=>e.ariaLabel)""")

    def open_selector(self, names, selected="All agents"):
        self.selector(selected)
        self.click_id(SELECTOR)
        rows = r88.until(self.options, lambda options: len(options) == len(names)+1,
                         "real canvas dropdown did not expose its menu choices")
        assert [row["name"] for row in rows] == ["All agents", *names], rows
        assert [row["name"] for row in rows if row["checked"] == "true"] == [selected], rows
        assert self.js(f"""(() => {{
          const element=document.querySelector('[data-op-a11y-id="{SELECTOR}"]');
          return element.getAttribute('aria-haspopup') === 'menu' &&
                 element.getAttribute('aria-expanded') === 'true' &&
                 document.getElementById(element.getAttribute('aria-controls'))?.role === 'menu';
        }})()""")
        return rows

    def member_frames(self, case, roster):
        grouped = [[] for _ in roster]
        frames = self.turn(case)["frames"]
        ids = [row["member"] for row in roster]
        for frame in frames:
            if "teamNarration" not in frame:
                continue
            scope = frame["teamNarration"]
            assert scope["v"] == 1 and scope["member"] in ids, scope
            i = ids.index(scope["member"])
            text = frame["thinking"].strip()
            assert text.startswith(f'• {roster[i]["assignment"]["name"]} ·'), text
            assert "skill" not in text.lower() and "tokens" not in text.lower(), text
            grouped[i].append(text)
        assert all(grouped), grouped
        return grouped

    def member_view(self, case, entry, lines, siblings):
        name = entry["assignment"]["name"]
        title = self.selector(name)
        notes = r88.until(self.notes, lambda notes: len(notes) == 2, "member transcript not exposed")
        assert self.turn(case)["user"] == notes[0], notes
        assert notes[1] == "\n".join(lines), notes
        assert all(f"• {sibling} ·" not in notes[1] for sibling in siblings), notes
        assert self.control(lambda row: row["name"].startswith(f"{name} · ")), self.controls()
        assert not any(self.control(lambda row: row["name"].startswith(f"{other} · "))
                       for other in siblings), self.controls()
        return {"selector": title["name"], "narrationLines": len(lines), "first": lines[0], "last": lines[-1]}

    def finished(self, case, route, count, committed, stopped=()):
        super().finished(case, route, count, committed, stopped)
        if case == "queued":
            roster = self.roster(case)
            names = [row["assignment"]["name"] for row in roster]
            self.click_id(self.open_selector(names)[2]["id"])
            self.selector(names[1])
            notes = r88.until(self.notes, bool, "stopped member lost its original brief")
            assert notes == [self.turn(case)["user"]], notes
            assert self.control(lambda row: row["name"].startswith(f"{names[1]} · Stopped ·"))
            self.click_id(self.open_selector(names, names[1])[0]["id"])
            self.selector("All agents")
            self.receipts["r268-queued-without-narration"] = True
        if case != "serial":
            return
        roster = self.roster(case)
        names = [row["assignment"]["name"] for row in roster]
        lines = self.member_frames(case, roster)
        before_doc = self.document()
        before_turns = self.js("r14.turns.length")
        rows = self.open_selector(names)
        self.shot("01-agent-conversations-menu", r88.SIZE)
        self.key("End")
        self.focus(rows[2]["id"], "keyboard-focused-second-agent")
        self.key("Enter")
        second = self.member_view(case, roster[1], lines[1], names[:1])
        self.shot("02-second-agent-conversation", r88.SIZE)
        self.resize(WIDE)
        self.member_view(case, roster[1], lines[1], names[:1])
        self.shot("02-second-agent-conversation-wide", WIDE)
        self.resize(r88.SIZE)
        self.open_selector(names, names[1])
        self.key("Escape")
        self.selector(names[1])
        first_row = self.open_selector(names, names[1])[1]
        self.click_id(first_row["id"])
        first = self.member_view(case, roster[0], lines[0], names[1:])
        all_row = self.open_selector(names, names[0])[0]
        self.click_id(all_row["id"])
        self.selector("All agents")
        assert not self.notes()
        assert self.document() == before_doc and self.js("r14.turns.length") == before_turns
        self.receipts["r268-sequential"] = {"views": [first, second], "noWriteOrNewTurn": True}

    def scenario(self, work, trace):
        super().scenario(work, trace)
        self.open_run()
        self.choose_count(r88.TWO)
        self.click_id(WHOLE)
        self.update("switches-to-separate-versions", lambda u:
                    u["ids"].get(str(EXPLORE), {}).get("name", "").endswith("Off")
                    and u["ids"].get(str(WHOLE), {}).get("pressed") == "true")
        self.click_id(43012)
        trace.hold("parallel", "A", "B")
        self.send_case("parallel")
        try:
            peak = r88.until(trace.snapshot, lambda value: value["peak"].get("parallel", 0) >= 2,
                             "both providers must be in flight")
            roster = r88.until(lambda: self.roster("parallel"), lambda rows: len(rows) == 2,
                               "two parallel admissions")
            names = [row["assignment"]["name"] for row in roster]
            row = self.open_selector(names)[2]
            self.click_id(row["id"])
            lines = self.member_frames("parallel", roster)
            live = self.member_view("parallel", roster[1], lines[1], names[:1])
            assert self.control(lambda r: r["name"].startswith(f"{names[1]} · Running ·"))
            self.shot("03-second-agent-while-both-run", r88.SIZE)
        finally:
            trace.release("parallel")
        self.finished("parallel", "variants", 2, [0, 1])
        lines = self.member_frames("parallel", roster)
        r88.until(self.notes, lambda notes: len(notes) == 2 and notes[1] == "\n".join(lines[1]),
                  "settled progress did not update the selected conversation")
        settled = self.member_view("parallel", roster[1], lines[1], names[:1])
        assert settled["narrationLines"] > live["narrationLines"]
        before_doc = self.document()
        before_turns = self.js("r14.turns.length")
        self.click_id(self.open_selector(names, names[1])[0]["id"])
        self.selector("All agents")

        # A newer run can reuse both display names and ordinals. Open the
        # earlier real receipt, not a row from the just-finished run.
        old_case = "serial"
        old = self.roster(old_case)
        old_name = old[0]["assignment"]["name"]
        assert old[0]["member"] != roster[0]["member"]
        self.scroll_to_top()
        header = r88.until(lambda: self.control(lambda item: item["name"].startswith(f"{old_name} · Completed ·")),
                           bool, "older run's record did not return into view")
        self.click_id(header["id"])
        old_button = r88.until(lambda: self.control(lambda item: item["name"] == f"Open conversation · {old_name}"),
                               bool, "older real record cannot reopen its conversation")
        opened = self.control(lambda item: item["id"] == header["id"])
        assert old[0]["member"]["sessionId"] in opened["detail"], opened
        self.click_id(old_button["id"])
        older = self.member_view(old_case, old[0], self.member_frames(old_case, old)[0],
                                 [old[1]["assignment"]["name"]])
        self.click_id(self.open_selector([row["assignment"]["name"] for row in old], old_name)[0]["id"])
        self.selector("All agents")
        assert self.document() == before_doc and self.js("r14.turns.length") == before_turns

        editor_sha = hashlib.sha256((self.args.bundle / "op_host_web_bg.wasm").read_bytes()).hexdigest()
        with urlopen(urljoin(self.url, "/pkg/op_host_web_bg.wasm"), timeout=8) as served:
            assert hashlib.sha256(served.read()).hexdigest() == editor_sha
        self.receipts["r268"] = {
            "editorSha256": editor_sha, "viewports": [r88.SIZE, WIDE], "serial": self.receipts["r268-sequential"],
            "parallel": {"peak": peak["peak"]["parallel"], "live": live, "settled": settled},
            "olderRun": older, "noWriteOrNewTurn": True,
            "memberStopStatus": self.receipts["accepted-stop-before-a-release"]["status"],
            "terminalStoppedSlots": self.receipts["queued"]["stopped"],
            "queuedStopHasNoInventedNarration": self.receipts["r268-queued-without-narration"],
            "authoredDesigns": r88.markers(before_doc),
        }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("daemon", "bundle", "out"):
        parser.add_argument(f"--{arg}", required=True, type=Path)
    parser.set_defaults(headless=True, before=False)
    replay = ConversationReplay(parser.parse_args())
    try:
        replay.run()
        (replay.output / "conversation-result.json").write_text(
            json.dumps(replay.receipts["r268"], ensure_ascii=False, indent=2) + "\n"
        )
    finally:
        replay.close()
    print("R268 separated real member progress without changing the design or starting a chat turn")
