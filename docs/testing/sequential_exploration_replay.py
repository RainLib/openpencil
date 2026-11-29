#!/usr/bin/env python3
"""Run R14 through trusted Chrome input and an actual fresh managed daemon."""

import argparse
import json
from pathlib import Path
import shutil
from urllib.request import urlopen

from editor_menus_replay import NARROW, WIDE, MenusReplay
from editor_navigation_replay import all_nodes
from goodies_asset_center_replay import FILE_MENU, FILE_TRIGGER, ROOT, preview_pixels, until
from sequential_model_fixture import AZURE, EMBER, BRIEF, local_models


RUN, PARENT, CHILD, SEARCH, WHOLE, EXPLORE, SLOT_B = 43000, 43001, 43002, 43003, 43021, 43022, 43041
OFF, TWO, THREE, FOUR = 43030, 43032, 43033, 43034
LAYOUT, STYLE, CREATIVE = 43050, 43051, 43052

PROBE = r"""(() => {
  const audit = window.r14 = { turns:[], receipts:[], stops:[], ime:[],
    pulls:[], saves:[], holdPull:false, pendingPull:null };
  const inspect = document.querySelector.bind(document);
  const titles = doc => {
    const names = [];
    const visit = nodes => {
      for (const node of nodes || []) {
        if (/^(Azure|Ember) Library /.test(node.content || '')) names.push(node.content);
        visit(node.children);
      }
    };
    visit(doc.children);
    for (const page of doc.pages || []) visit(page.children);
    return names.sort();
  };
  audit.releasePull = () => {
    const pending = audit.pendingPull;
    audit.holdPull = false;
    audit.pendingPull = null;
    pending?.();
    return !!pending;
  };
  const open = XMLHttpRequest.prototype.open, send = XMLHttpRequest.prototype.send;
  XMLHttpRequest.prototype.open = function(method, url) {
    const here = new URL(url, location.href);
    if (here.origin === location.origin) {
      this.r14Path = here.pathname;
      this.r14Method = method;
    }
    return open.apply(this,arguments);
  };
  XMLHttpRequest.prototype.send = function(body) {
    const path = this.r14Path;
    if (path === '/api/ai/standard') {
      const obj = JSON.parse(body);
      const turn = { user:obj.user, route:obj.launchRoute, count:obj.variantCount, mode:obj.iterationMode,
        model:obj.model, models:obj.variantModels, idle:false, frames:[], at:performance.now() };
      audit.turns.push(turn);
      let parsed = 0;
      const read = () => {
        const blocks = (this.responseText || '').split('\n\n').slice(0,-1);
        for (const block of blocks.slice(parsed)) {
          const row = block.trim().split('\n').find(line=>line.startsWith('data: '));
          if (row) turn.frames.push({at:performance.now(), ...JSON.parse(row.slice(6))});
        }
        parsed = blocks.length;
      };
      this.addEventListener('progress',read);
      this.addEventListener('loadend',() => { read(); turn.idle = true; turn.status = this.status; });
    } else if (path === '/api/mcp/document' && this.r14Method === 'GET') {
      this.addEventListener('loadend',() => {
        if (this.status !== 200) return;
        const { document, version } = JSON.parse(this.responseText);
        audit.pulls.push({ version, titles:titles(document) });
      });
      if (audit.holdPull) {
        // Delay the read only. The captured request is sent unchanged after
        // the real stale Save reply, and no HTTP payload is mocked.
        audit.pendingPull = () => send.apply(this,arguments);
        return;
      }
    } else if (path === '/api/file/save' || path === '/api/ai/team/stop') {
      this.addEventListener('loadend',() => audit.receipts.push({path,status:this.status}));
      if (path === '/api/file/save') {
        const {document,baseVersion} = JSON.parse(body);
        this.addEventListener('loadend',() => {
          const {version} = JSON.parse(this.responseText);
          audit.saves.push({baseVersion,version,status:this.status,titles:titles(document)});
        });
      } else {
        const {member,scope} = JSON.parse(body);
        this.addEventListener('loadend',() => audit.stops.push({member,scope,status:this.status}));
      }
    }
    return send.apply(this,arguments);
  };
  document.addEventListener('beforeinput', e => {
    if (e.target?.id === 'op-ime-input') audit.ime.push({
       at:performance.now(), trusted:e.isTrusted, text:e.data, type:e.inputType,
       owner:e.target.getAttribute('data-op-a11y-id')
    });
  }, true);
  return !!inspect('#op');
})()"""


def markers(doc):
    return sorted(node["content"] for node in all_nodes(doc)
                  if isinstance(node.get("content"), str)
                  and node["content"].startswith(("Azure Library ", "Ember Library ")))


class SequentialReplay(MenusReplay):
    def option(self, ident):
        return self.js(f"""(() => {{
          const el = document.querySelector('[data-op-a11y-id="{ident}"]');
          return el && {{label:el.getAttribute('aria-label'), disabled:el.getAttribute('aria-disabled'),
                        selected:el.getAttribute('aria-selected'), pressed:el.getAttribute('aria-pressed')}};
        }})()""")

    def focus(self, ident, label):
        return self.update(label, lambda u: u["focusId"] == str(ident))

    def focus_button(self, ident):
        assert self.js(f"""(() => {{
          const e = document.querySelector('[data-op-a11y-id="{ident}"]');
          e.focus(); return document.activeElement === e;
        }})()""")

    def keyboard_file_save(self):
        self.focus_button(FILE_TRIGGER)
        self.key("Enter")
        self.focus(FILE_MENU, "file-menu-focus")
        save_id = self.js(f"""[...document.querySelector('[data-op-a11y-id="{FILE_MENU}"]')
            .querySelectorAll('[role="menuitem"]')].find(e => e.ariaLabel === 'Save')?.dataset.opA11yId""")
        assert save_id, "File menu did not offer an actual Save"
        # The bundled-library row changes the numeric Save ID. Follow the
        # visible semantic label using the real menu's keyboard navigation.
        self.key("Home")
        active = until(lambda: self.keyboard_active(FILE_MENU), bool,
                       "File menu did not focus its first keyboard choice")
        for _ in range(10):
            if active == save_id:
                self.key("Enter")
                return
            self.key("ArrowDown")
            active = until(lambda: self.keyboard_active(FILE_MENU),
                           lambda row: row and row != active, "File menu arrow did not move focus")
        raise AssertionError("Could not reach Save using the real menu's arrow keys")

    def absent(self, ident):
        until(self.ui, lambda u: str(ident) not in u["ids"], f"{ident} did not disappear")

    def live_row(self, ident):
        until(self.ui, lambda u: u["ids"].get(str(ident),{}).get("box"), f"{ident} did not render")

    def actual_ime(self, label):
        state = until(lambda: self.js("""({id:document.activeElement.id,
                         target:document.activeElement.getAttribute('data-op-a11y-id')})"""),
                      lambda f: f["id"] == "op-ime-input", label)
        self.receipts[label] = state

    def open_run(self):
        self.live_row(RUN)
        self.click_id(RUN)
        until(self.ui, lambda u: u["ids"].get(str(PARENT), {}).get("box", [0,0,0])[2] == 340,
              "Run Settings parent did not settle")

    def open_explore(self):
        self.click_id(EXPLORE)
        self.live_row(CHILD)
        until(self.ui, lambda u: u["ids"].get(str(CHILD), {}).get("box",[0,0,0])[2] > 63,
              "Exploration list did not settle")

    def choose_count(self, ident):
        self.open_explore()
        has_modes = self.option(LAYOUT) is not None
        option = ident - 1 if has_modes and ident != OFF else ident
        assert self.option(option)["disabled"] is None
        self.click_id(option)
        self.absent(CHILD)
        assert self.option(EXPLORE)["label"].endswith("Off" if option == OFF else str(option-OFF))
        if has_modes and ident != OFF:
            # The historical R14 fixtures intentionally distinguish every
            # authored title. Creative permits that copy change while still
            # exercising editing of the real predecessor in newer releases.
            self.focus_button(CREATIVE)
            self.key("Enter")
            until(lambda: self.option(CREATIVE), lambda row: row and row['pressed'] == 'true',
                  'Creative mode did not select')

    def send_case(self, case):
        self.key("Escape")
        self.absent(PARENT)
        self.actual_ime(f"{case}-actual-composer-focus")
        self.input("type", "--input", f"{BRIEF}. R14-{case}")
        self.key("Enter")
        until(lambda: self.turn(case), bool, f"{case}: real browser did not POST the brief")

    def turn(self, case):
        return self.js(f"""(() => {{
          const entry = r14.turns.find(turn => turn.user.endsWith('R14-{case}'));
          return entry ? {{...entry, frames:entry.frames.filter(frame=>!frame.teamControl)}} : null;
        }})()""")

    def finished(self, case, route, count, committed, stopped=()):
        turn = until(lambda: self.turn(case), lambda t: t and t["idle"], f"{case}: stream did not settle", 30)
        assert turn["status"] == 200 and turn["route"] == route and turn["count"] == count, turn
        assert turn["model"] == f"builtin:{AZURE}:{AZURE}", turn
        assert turn["models"] == [None, {"provider":"codex-cli", "builtinProviderId":EMBER, "model":EMBER}], turn
        events = [row for row in turn["frames"] if row.get("team", {}).get("kind") == "whole_design_variants"]
        team = [row["team"] for row in events]
        started = [v["member"]["index"] for v in team if v["phase"] == "started"]
        ready = [v["member"]["index"] for v in team if v["phase"] == "committed"]
        halted = [v["member"]["index"] for v in team
                  if v["phase"] == "finished" and v["outcome"] == "stopped"]
        assert sorted(ready) == sorted(committed) and halted == list(stopped), team
        if route == "sequentialVariants":
            assert started == ([0,1] if case == "cancel" else list(committed)), team
            for earlier, later in zip(started, started[1:]):
                left = next(i for i,v in enumerate(team) if v["member"]["index"] == earlier
                            and v["phase"] == "finished")
                right = next(i for i,v in enumerate(team) if v["member"]["index"] == later
                             and v["phase"] == "started")
                assert left < right, team
        self.receipts[case] = {"started":started,"committed":ready,"stopped":halted,
                               **{**turn, "frames":events}}

    def stop_queued_b(self):
        # This existing canvas transcript has no per-member DOM hit targets.
        # Locate its latest A/B/C row dots by the colors assigned by the real
        # queue, then click B's painted Stop, not the service directly.
        queued = until(lambda: self.js("""r14.turns.at(-1).frames.map(f=>f.team).filter(t=>
            t?.kind === 'whole_design_variants' && t.phase === 'queued')"""),
            lambda value:len(value)==3, "three registered whole-design members")
        colors = [bytes.fromhex(row["assignment"]["color"][1:]) for row in queued]
        x,y,w,h = self.ui()["ids"]["7000"]["box"]
        left, top, width, bottom = round(x+32), 112, 24, round(y+h-102)

        def painted_stop():
            path = self.shot("05-queued-before-click",WIDE)
            pixels = preview_pixels(path,(left,top,left+width,bottom))
            bpp = len(pixels)//(width*(bottom-top))
            matches = [set() for _ in colors]
            for i in range(0,len(pixels),bpp):
                for color, rows in zip(colors,matches):
                    if pixels[i:i+3] == color:
                        rows.add(top+i//(width*bpp))
            found = [r for r in matches[0] if r+41 in matches[1] and r+82 in matches[2]]
            return (x+w-46,max(found)+46) if found else None

        point = until(painted_stop,bool,"queued A/B/C canvas rows were not readable",8)
        self.click(*point)
        receipt = until(lambda: self.js("r14.stops.at(-1) || null"),
                        lambda r: r and r.get("member") == queued[1]["member"] and r["status"] == 202,
                        "B's painted Stop did not request a real per-member cancellation", 6)
        self.receipts["queued-member-stop"] = {"point":point,"receipt":receipt}

    def run(self):
        work = self.output/"fixture.op"
        shutil.copyfile(ROOT/"docs/testing/fixtures/goodies-shader-shape.op",work)
        with local_models() as (trace, configs):
            try:
                self.scenarios(work, trace, configs)
            finally:
                (self.output/"providers.json").write_text(json.dumps(trace.snapshot(),indent=2)+"\n")

    def scenarios(self, work, trace, configs):
        config = self.output/"r14-config"
        config.mkdir(exist_ok=True)
        (config/"settings.json").write_text(json.dumps({
            "version":1,"locale":"en-US","theme":"dark","builtin_agents":configs,
        }))
        self.launch("r14",work)
        self.js("(localStorage.setItem('openpencil-rust-web-settings::anon',"
                "'{\"version\":1,\"locale\":\"en-US\"}'),true)")
        self.input("goto","--url",self.url)
        until(lambda: self.js("performance.getEntriesByType('resource').some(e => e.name.includes('/api/ai/models'))"),
              bool, "document did not request the actual daemon catalog")
        self.resize(WIDE)
        assert self.js(PROBE)
        with urlopen(self.url+"api/ai/models", timeout=4) as res:
            catalog = json.load(res)
        assert {row["builtinProviderId"] for row in catalog if row.get("localSequential")} == {AZURE,EMBER}
        self.receipts["catalog"] = catalog

        # R02 focus still belongs to the child, then its opener, then composer.
        self.open_run()
        self.open_explore()
        self.focus(OFF,"off-initially-focused")
        has_modes = self.option(LAYOUT) is not None
        expected = None if has_modes else "true"
        assert self.option(43031)["disabled"] == self.option(43035)["disabled"] == expected
        assert all(self.option(i)["disabled"] is None for i in (TWO,THREE,FOUR))
        self.shot("01-supported-explore",WIDE)
        self.key("ArrowDown")
        self.focus(TWO - int(has_modes),"move-focus-without-submitting")
        self.key("Escape")
        self.absent(CHILD)
        self.focus(EXPLORE,"first-escape-returns-to-combobox")
        assert self.option(EXPLORE)["label"].endswith("Off")
        self.shot("02-first-escape",WIDE)
        self.key("Escape")
        self.absent(PARENT)
        self.actual_ime("second-escape-returns-to-ime")
        self.shot("03-second-escape",WIDE)

        self.resize(NARROW)
        self.open_run()
        self.open_explore()
        self.focus(OFF,"narrow-off-focus")
        assert self.option(THREE)["disabled"] is None
        self.shot("03-narrow-supported-explore",NARROW)
        self.key("Escape")
        self.absent(CHILD)
        self.focus(EXPLORE,"narrow-child-escape")
        self.key("Escape")
        self.absent(PARENT)
        self.actual_ime("narrow-parent-escape")
        self.resize(WIDE)

        self.open_run()
        self.choose_count(TWO)
        self.click_id(SLOT_B)
        self.live_row(SEARCH)
        self.actual_ime("model-search-owns-ime")
        self.input("type","--input","r14-ember")
        self.key("ArrowDown")
        self.focus(44002,"keyboard-focuses-ember")
        self.key("Enter")
        self.absent(CHILD)
        assert EMBER in self.option(SLOT_B)["label"]
        self.shot("04-two-version-models",WIDE)
        self.send_case("serial")
        self.finished("serial","sequentialVariants",2,[0,1])
        assert trace.snapshot()["peak"]["serial"] == 1
        assert {r["model"] for r in trace.starts("serial") if r["slot"] == "A"} == {AZURE}
        assert {r["model"] for r in trace.starts("serial") if r["slot"] == "B"} == {EMBER}
        self.shot("05-serial-landed",WIDE)

        self.open_run()
        self.choose_count(THREE)
        trace.hold("queued","A")
        self.send_case("queued")
        until(lambda: trace.starts("queued"),lambda rows:any(r["phase"]=="generator" for r in rows),
              "no real A generation to hold")
        assert {r["slot"] for r in trace.starts("queued")} == {"A"}
        self.stop_queued_b()
        trace.release("queued")
        self.finished("queued","sequentialVariants",3,[0,2],[1])
        assert {r["slot"] for r in trace.starts("queued")} == {"A","C"}
        assert trace.snapshot()["peak"]["queued"] == 1

        self.open_run()
        trace.hold("cancel","B")
        self.send_case("cancel")
        until(lambda:trace.starts("cancel"),lambda rows:any(r["phase"]=="generator" and r["slot"]=="B" for r in rows),
              "B never reached the provider before whole-run stop")
        assert not self.turn("cancel")["idle"], "B was not live before Stop"
        self.shot("06-cancel-while-b-runs",WIDE)
        x,y,w,h = self.ui()["ids"]["7000"]["box"]
        # Actual dock's rightmost footer circle uses the existing 16+14 px inset.
        self.click(x+w-30,y+h-20)
        self.finished("cancel","sequentialVariants",3,[0],[1,2])
        stopped = until(trace.snapshot,lambda rows:any(e["event"]=="peer-closed" and e["case"]=="cancel"
                        for e in rows["events"]),"local B server did not see the aborted socket")
        trace.release("cancel")
        assert stopped["peak"]["cancel"] == 1
        assert {r["slot"] for r in trace.starts("cancel")} == {"A","B"}
        assert self.js("r14.stops.at(-1)") == {"scope":"run","status":202}

        before_parallel = sorted(["Azure Library serial A", "Ember Library serial B",
            "Azure Library queued A", "Azure Library queued C", "Azure Library cancel A"])
        browser_base = until(lambda: self.js("r14.pulls.at(-1) ?? null"),
                             lambda r: r and r["titles"] == before_parallel,
                             "the five previously landed designs did not reach the browser")
        self.open_run()
        self.click_id(WHOLE)  # Explicitly switching strategy turns serial Off.
        self.update("whole-switches-serial-off", lambda u:
                    u["ids"].get(str(EXPLORE),{}).get("name","").endswith("Off")
                    and u["ids"].get(str(WHOLE),{}).get("pressed") == "true")
        self.click_id(43012)
        assert self.js("(r14.holdPull = true)")
        trace.hold("parallel","A","B")
        self.send_case("parallel")
        until(trace.snapshot,lambda value:value["peak"].get("parallel",0) >= 2,
              "two parallel directions never overlapped at the fake providers")
        trace.release("parallel")
        self.finished("parallel","variants",2,[0,1])
        self.receipts["ime"] = self.js("r14.ime")
        assert any(x.get("trusted") and x.get("text") == "r14-ember" for x in self.receipts["ime"])

        expected = sorted(before_parallel + ["Azure Library parallel A", "Ember Library parallel B"])
        disk_before = work.read_bytes()
        with urlopen(self.url+"api/mcp/document", timeout=4) as res:
            landed = json.load(res)
        assert markers(landed["document"]) == expected
        assert landed["version"] > browser_base["version"]
        until(lambda: self.js("!!r14.pendingPull"),bool,"parallel result pull did not reach the hold")
        self.keyboard_file_save()
        refused = until(lambda: self.js("r14.saves.at(-1) ?? null"),bool,"no stale Save receipt")
        assert refused == {"baseVersion":browser_base["version"], "version":landed["version"],
                           "status":409, "titles":before_parallel}, refused
        assert work.read_bytes() == disk_before
        with urlopen(self.url+"api/mcp/document", timeout=4) as res:
            assert json.load(res) == landed, "stale Save changed the live daemon document"
        self.receipts["stale-save"] = {**refused, "unchangedDisk":True, "unchangedDaemon":True}
        self.shot("07-stale-save-refused",WIDE)

        assert self.js("r14.releasePull()")
        until(lambda: self.js("r14.pulls.at(-1) ?? null"),
              lambda r: r and r == {"version":landed["version"],"titles":expected},
              "the browser did not catch up to the protected seven designs")
        self.shot("07-parallel-landed",WIDE)
        self.keyboard_file_save()
        self.receipts["save"] = until(lambda:self.js("r14.receipts"),lambda rows:
             {"path":"/api/file/save","status":200} in rows, "File Save did not write a real daemon file")
        accepted = self.js("r14.saves.at(-1)")
        assert accepted == {"baseVersion":landed["version"],"version":landed["version"]+1,
                            "status":200,"titles":expected}, accepted
        self.receipts["saved-version"] = accepted
        saved = json.loads(work.read_text())
        assert markers(saved) == expected, markers(saved)
        closed_profile = self.chrome
        closed_profile.stdin.close()
        assert closed_profile.wait(timeout=10) == 0
        self.chrome = None
        reopen = self.output/"reopened.op"
        shutil.copyfile(work,reopen)
        boot = self.launch("reopened",reopen)
        assert markers(boot) == expected
        until(lambda:self.js("performance.getEntriesByType('resource').some(e=>e.name.includes('/api/mcp/document'))"),
              bool,"reopened canvas did not load the committed file")
        self.shot("08-independent-reopen",WIDE)
        self.receipts["reopened"] = expected


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--daemon", type=Path, required=True)
    cli.add_argument("--bundle", type=Path, required=True)
    cli.add_argument("--out", type=Path, required=True)
    cli.set_defaults(headless=True)
    run = SequentialReplay(cli.parse_args())
    try:
        run.run()
    finally:
        run.close()
    print("R14 actual CanvasKit serial/parallel, cancellation and reopen passed")
