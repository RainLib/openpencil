#!/usr/bin/env python3
"""Exercise O01/O02 against the real CanvasKit editor and loopback daemon."""

import argparse
import base64
import json
from pathlib import Path
import struct
from urllib.request import urlopen

from goodies_asset_center_replay import ROOT, WIDE, Replay, preview_pixels, until


PANEL, FIELD, LIST, CLOSE, EMPTY, COMMANDS, FIND = range(43200, 43207)
INSPECTOR = 2000
NARROW = {"w": 520, "h": 470, "dpr": 2, "scale": 1, "dark": True}
TARGET = [369.0, 144.06, 560.0, 448.0]


PROBE = r"""(() => {
  const audit = window.__editorNavAudit = {trace: null, images: {}, lastIme: []};
  const el = (id) => document.querySelector(`[data-op-a11y-id="${id}"]`);
  const bounds = (id) => el(id)?.dataset.opBounds?.split(',').map(Number) || null;
  const focus = () => {
    const e = document.activeElement;
    return {id:e?.id || e?.tagName, label:e?.getAttribute('aria-label') || null,
            tag:e?.tagName, role:e?.getAttribute('role') || null};
  };
  const read = () => ({panel:bounds(43200), input:bounds(43201), focus:focus(),
                       visibility:document.visibilityState});
  const width = (p) => p ? p[2]-p[0] : null;
  const shot = (name) => {
    // Read the actual canvas just painted, on the observer microtask before
    // frames advance. Match Orca's exported CSS-pixel screenshot size.
    const source = document.getElementById('op');
    const copy = document.createElement('canvas');
    copy.width = innerWidth;
    copy.height = innerHeight;
    const ctx = copy.getContext('2d');
    ctx.drawImage(source, 0, 0, copy.width, copy.height);
    const data = ctx.getImageData(649, 184, 1, 1).data;
    audit.images[name] = {png:copy.toDataURL(), sample:Array.from(data)};
  };
  audit.arm = (mode, eventType, capture) => {
    audit.images = {};
    const trace = audit.trace = {mode, eventType, before:read(), frames:[], focusEvents:[], done:false};
    const start = event => {
      if (!event.isTrusted) return;
      window.removeEventListener(eventType, start, true);
      const stamp = performance.now();
      trace.trusted = true;
      let terminal = null;
      let last = JSON.stringify(trace.before);
      const onFocus = e => trace.focusEvents.push(
        {type:e.type, at:performance.now()-stamp, focus:focus(), target:e.target?.id || e.target?.tagName});
      document.addEventListener('focusin', onFocus, true);
      document.addEventListener('focusout', onFocus, true);
      const sample = source => {
        const value = read();
        const at = Math.round((performance.now()-stamp)*10)/10;
        trace.frames.push({at, source, ...value});
        last = JSON.stringify(value);
        const w = width(value.panel);
        if ((['open','static-open'].includes(mode) && w !== null && Math.abs(w-560) < .01) ||
            (['close','static-close'].includes(mode) && !value.panel) ||
            (mode === 'find' && !!value.input) ||
            (mode === 'cancel' && !value.panel) || mode === 'unchanged') terminal ??= at;
        if (capture && mode === 'open' && w !== null && w < 548.9 && !audit.images.start) {
          shot('start');
        }
        if (capture && w !== null && w > 549.0 && w < 559.6 && !audit.images.mid) {
          shot('mid');
        }
        return at;
      };
      const observation = new MutationObserver(() => {
        if (JSON.stringify(read()) !== last) sample('painted-bounds');
      });
      observation.observe(document.getElementById('op-a11y-mirror'),
        {subtree:true, childList:true, attributes:true, attributeFilter:['data-op-bounds','aria-label']});
      const tick = () => {
        const elapsed = sample('rAF');
        if (elapsed < 8000 && (terminal === null || elapsed-terminal < 160)) {
          requestAnimationFrame(tick);
        } else {
          observation.disconnect();
          document.removeEventListener('focusin', onFocus, true);
          document.removeEventListener('focusout', onFocus, true);
          trace.done = true;
        }
      };
      requestAnimationFrame(tick);
    };
    window.addEventListener(eventType, start, true);
    return true;
  };
  for (const kind of ['beforeinput','compositionstart','compositionupdate','compositionend']) {
    document.addEventListener(kind, e => {
      if (e.target?.id === 'op-ime-input') audit.lastIme.push(
        {kind, trusted:e.isTrusted, text:e.data, inputType:e.inputType || null, composing:!!e.isComposing});
    }, true);
  }
  return true;
})()"""


def all_nodes(scene):
    for n in scene.get("children") or []:
        yield n
        yield from all_nodes(n)
    for page in scene.get("pages") or []:
        yield from all_nodes(page)


class NavigationReplay(Replay):
    def node(self, ident):
        return self.ui()["ids"].get(str(ident))

    def field(self):
        return self.js("""(() => {
          const i = document.getElementById('op-ime-input');
          const f = document.activeElement;
          const target = document.getElementById(i.getAttribute('aria-activedescendant'));
          return {active:f===i, focus:f?.id || f?.tagName, label:i.getAttribute('aria-label'),
                  tag:i.tagName, role:i.getAttribute('role'), value:i.value,
                  parent:i.parentElement?.getAttribute('data-op-a11y-id'),
                  current:target?.getAttribute('aria-label') || null,
                  controls:document.getElementById(i.getAttribute('aria-controls'))?.getAttribute('role') || null};
        })()""")

    def focused(self, label, field):
        data = until(self.field, lambda i: i["active"] and i["label"] == field, label)
        assert data["tag"] == "INPUT" and data["role"] == "combobox"
        assert data["parent"] == str(PANEL) and data["controls"] == "listbox"
        self.receipts[label] = data
        return data

    def body(self, label, visual=True):
        data = until(self.field, lambda i: i["focus"] == "BODY" and not i["active"], label)
        if visual:
            self.update(label + "-no-panel", lambda u: str(PANEL) not in u["ids"])
        self.receipts[label] = data

    def result(self, label):
        options = [(int(i), n) for i, n in self.ui()["ids"].items() if
                   n["role"] == "option" and n["name"] and label.casefold() in n["name"].casefold()]
        assert len(options) == 1, (label, options)
        return options[0][0]

    def type_query(self, text):
        self.input("type", "--input", text)
        until(self.field, lambda i: i["value"] == text, "Search query did not match sent text")

    def expect_selection(self, ids, label):
        def read():
            with urlopen(self.url + "api/mcp/selection", timeout=4) as res:
                return json.load(res)
        data = until(read, lambda s: s["selectedIds"] == ids, label)
        self.receipts[label] = data

    def position(self, ident):
        return next(n["x"] for n in all_nodes(self.document()) if n["id"] == ident)

    def trace(self, name, motion, kind, action, capture=False):
        assert self.js(f"window.__editorNavAudit.arm({json.dumps(motion)}, {json.dumps(kind)}, {json.dumps(capture)})")
        action()
        data = until(lambda: self.js("window.__editorNavAudit.trace"), lambda f: f and f["done"],
                     f"{name} did not record real events", 12)
        assert data["trusted"] and data["frames"]
        if motion in ("open", "close"):
            values = [f["panel"] for f in data["frames"] if f["panel"]]
            assert values, name
            for x, y, right, bottom in values:
                assert abs(y - TARGET[1]) < .03 and abs((x+right)*.5 - 649) < .03
                assert 548.76 <= right-x <= 560.03
                assert abs((right-x)/560 - (bottom-y)/448) < .0002
            if motion == "open":
                assert abs(values[-1][2] - values[-1][0] - 560) < .03
            else:
                assert not data["frames"][-1]["panel"]
        if motion == "unchanged":
            assert data["before"]["panel"] is None
            assert all(f["panel"] is None and f["focus"]["id"] == "BODY" for f in data["frames"])
        if motion == "static-open":
            values = [f["panel"] for f in data["frames"] if f["panel"]]
            assert values and all(abs(p[2]-p[0]-560) < .03 for p in values)
        if motion == "static-close":
            assert any(not f["panel"] for f in data["frames"])
            assert all(not f["panel"] or abs(f["panel"][2]-f["panel"][0]-560) < .03
                       for f in data["frames"])
        if capture:
            for phase in ("start", "mid"):
                snap = self.js(f"({{snap:window.__editorNavAudit.images.{phase} || null}})")["snap"]
                if snap and snap["sample"][3] == 255:
                    value = base64.b64decode(snap["png"].split(",", 1)[1])
                    assert struct.unpack_from(">II", value, 16) == (WIDE["w"], WIDE["h"])
                    (self.output / f"{name}-{phase}.png").write_bytes(value)
                    data[f"{phase}Png"] = {"sampleRGBA": snap["sample"], "source": "painted CanvasKit canvas"}
        (self.output / f"{name}.json").write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n")
        self.receipts[name] = {k:v for k,v in data.items() if k != "frames"}
        print(name, flush=True)

    def assert_box(self, expected, label):
        data = self.update(label, lambda u: str(PANEL) in u["ids"] and
                           all(abs(a-b) < .04 for a,b in zip(u["ids"][str(PANEL)]["box"], expected)))
        return data["ids"][str(PANEL)]["box"]

    def run(self):
        fixture = json.loads((ROOT / "docs/testing/fixtures/editor-ux-pair.op").read_text())
        fixture["editorMeta"].pop("scenario", None)
        next(n for n in all_nodes(fixture) if n["id"] == "accent-card")["name"] = "Rectangle Accent"
        local = self.output / "editor-navigation.op"
        local.write_text(json.dumps(fixture))
        self.launch("navigation", local)
        assert self.js("(localStorage.setItem('openpencil-rust-web-settings::anon',"
                       "'{\"version\":1,\"locale\":\"en-US\"}'),true)")
        self.input("goto", "--url", self.url)
        self.update("localized-nav", lambda u: u["ids"].get(str(COMMANDS), {}).get("name") == "Command palette")
        self.resize(WIDE)
        assert self.js(PROBE)

        # Acquire a real selection before the measured actions. This also
        # avoids assuming a fixed pan/zoom for the synthetic startup document.
        self.key("Meta+f")
        self.focused("setup-find", "Find layers")
        self.type_query("square-card")
        self.click_id(self.result("Rectangle"))
        self.expect_selection(["square-card"], "setup-canvas-selection")
        self.body("setup-return")
        self.shot("01-editor-selected", WIDE)

        if "43000" in self.ui()["ids"]:
            self.click_id(43000)
            self.update("run-settings-before-palette", lambda u:
                        "43001" in u["ids"] and str(COMMANDS) not in u["ids"])
            self.key("Escape")
            self.update("run-settings-releases-input", lambda u:
                        "43001" not in u["ids"] and u["focus"]["id"] == "op-ime-input")
            self.expect_selection(["square-card"], "run-settings-keeps-selection")

        self.trace("02-mouse-opening", "open", "mousedown", lambda: self.click_id(COMMANDS), capture=True)
        self.assert_box(TARGET, "palette-geometry")
        self.focused("palette-focus", "Search actions…")
        disabled = self.node(self.result("Undo"))
        assert disabled["name"] == "Undo"
        assert self.js("({disabled:[...document.querySelectorAll('[role=option]')]"
                       ".find(e=>e.getAttribute('aria-label')==='Undo')?.getAttribute('aria-disabled')})")["disabled"] == "true"
        self.shot("03-command-palette", WIDE)
        self.trace("04-escape-motion", "close", "keydown", lambda: self.key("Escape"), capture=True)
        self.body("palette-escape")
        self.expect_selection(["square-card"], "palette-keeps-selection")
        self.shot("05-closed", WIDE)

        self.key("ArrowRight")
        until(lambda: self.position("square-card"), lambda x: x == 59, "Nudge after Escape")
        self.trace("06-keyboard-opening", "open", "keydown", lambda: self.key("Meta+p"), capture=True)
        self.focused("keyboard-pal", "Search actions…")
        self.type_query("Undo")
        assert self.field()["current"] == "Undo"
        self.shot("07-filtered-real-undo", WIDE)
        self.key("Enter")
        self.body("undo-return")
        until(lambda: self.position("square-card"), lambda x: x == 58, "Palette Undo did not execute")
        self.receipts["actual-undo"] = {"before": 59, "after": 58}

        self.update("inspector-before-find", lambda u: str(INSPECTOR) in u["ids"])
        before_find = self.document()
        before_find_png = self.shot("07b-inspector-before-find", WIDE)
        self.trace("08-mouse-find-instant", "find", "mousedown", lambda: self.click_id(FIND))
        self.focused("find-focus", "Find layers")
        self.expect_selection([], "find-clears-selection")
        assert self.node(INSPECTOR) is None
        find_png = self.shot("08-find-open", WIDE)
        canvas_pixel = (900, 680, 901, 681)
        frame_pixel = (700, 160, 701, 161)
        canvas_before = list(preview_pixels(before_find_png, canvas_pixel))
        canvas_find = list(preview_pixels(find_png, canvas_pixel))
        frame_before = list(preview_pixels(before_find_png, frame_pixel))
        frame_find = list(preview_pixels(find_png, frame_pixel))
        assert canvas_before == canvas_find == [24, 24, 27]
        assert frame_before == [255, 255, 255] and all(
            abs(a-b) <= 2 for a,b in zip(frame_find, [116, 116, 118]))
        self.receipts["find-scrim"] = {"canvas":canvas_find, "frameBefore":frame_before, "frameFind":frame_find}
        self.type_query("Rectangle")
        assert len([n for n in self.ui()["ids"].values() if n["role"] == "option"]) == 2
        self.shot("09-find-results", WIDE)
        assert self.js("""(() => {
          document.activeElement.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true,data:''}));
          return true;
        })()""")
        self.trace("10-find-escape", "cancel", "keydown", lambda: self.key("Escape"))
        self.body("find-escape")
        assert self.js("""(() => {
          const receiver = document.getElementById('op-ime-input');
          receiver.dispatchEvent(new CompositionEvent('compositionend',{bubbles:true,data:'discarded after Escape'}));
          return !receiver.value;
        })()""")
        self.expect_selection([], "find-no-restoration")
        snap_first = self.shot("10-find-cancel", WIDE)
        self.trace("11-second-escape", "unchanged", "keydown", lambda: self.key("Escape"))
        snap_second = self.shot("11-editor-after-second-escape", WIDE)
        self.expect_selection([], "find-second-escape-same-selection")
        assert self.document() == before_find and self.node(INSPECTOR) is None
        assert preview_pixels(snap_first, (320, 145, 975, 860)) == preview_pixels(snap_second, (320, 145, 975, 860))

        self.key("Meta+f")
        self.focused("ime-find", "Find layers")
        assert self.js("""(() => {
          const i = document.activeElement;
          i.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true,data:''}));
          i.dispatchEvent(new CompositionEvent('compositionupdate',{bubbles:true,data:'hua'}));
          i.dispatchEvent(new InputEvent('beforeinput',{bubbles:true, inputType:'insertCompositionText',data:'hua',isComposing:true}));
          i.dispatchEvent(new CompositionEvent('compositionend',{bubbles:true,data:'画布样本'}));
          return true;
        })()""")
        until(self.field, lambda i: i["value"] == "画布样本", "IME commit missing or doubled")
        self.shot("12-find-ime-result", WIDE)
        self.click_id(self.result("Caption"))
        self.body("ime-result-return")
        self.expect_selection(["caption"], "ime-selected-canonical-node")
        self.key("ArrowRight")
        until(lambda: self.position("caption"), lambda x: x == 59, "Editor key did not return after click")
        self.key("Meta+z")
        until(lambda: self.position("caption"), lambda x: x == 58, "Undo shortcut after Find")
        self.receipts["ime-events"] = self.js("window.__editorNavAudit.lastIme")

        self.key("Meta+f")
        self.focused("find-arrows", "Find layers")
        self.type_query("Rectangle")
        first = self.field()["current"]
        self.key("ArrowDown")
        cursor = until(self.field, lambda field: field["current"] != first, "Find did not advance")
        self.key("Enter")
        self.body("find-keyboard-result-return")
        self.expect_selection(["accent-card" if "Accent" in cursor["current"] else "square-card"], "enter-selected-real-node")

        self.resize(NARROW)
        self.key("Meta+p")
        self.focused("narrow-pal-focus", "Search actions…")
        narrow = [16.0, .14*NARROW["h"], NARROW["w"]-32.0, NARROW["h"]*.86-16.0]
        self.assert_box(narrow, "narrow-pal")
        self.shot("13-narrow-palette", NARROW)
        viewport_before = self.document()
        assert not any(n["name"] == "Pen" for n in self.ui()["ids"].values() if n["role"] == "option")
        self.move(260, 295)
        self.input("mouse", "wheel", "--dy", "795")
        self.update("list-scroll-real-pen", lambda u: any(n["role"] == "option" and n["name"] == "Pen"
                    for n in u["ids"].values()))
        self.assert_box(narrow, "same-narrow-shell")
        self.shot("14-narrow-scroll", NARROW)
        assert viewport_before == self.document()
        self.click_id(self.result("Pen"))
        self.body("narrow-returns")
        self.key("v")
        assert viewport_before == self.document()
        self.key("Meta+p")
        self.focused("narrow-pal-empty-focus", "Search actions…")
        self.type_query("not-an-editor-command")
        self.update("narrow-pal-empty", lambda u: str(EMPTY) in u["ids"] and u["ids"][str(EMPTY)]["name"] == "No actions match")
        self.key("Enter")
        self.focused("empty-enter-has-no-action", "Search actions…")
        self.shot("14b-narrow-palette-empty", NARROW)
        self.key("Escape")
        self.body("narrow-pal-empty-return")
        self.key("Meta+f")
        self.focused("narrow-find", "Find layers")
        self.type_query("does-not-exist")
        self.update("narrow-empty", lambda u: str(EMPTY) in u["ids"] and u["ids"][str(EMPTY)]["name"] == "No layers match")
        self.shot("15-narrow-find-empty", NARROW)
        self.key("Escape")
        self.body("narrow-find-cancel")

        self.resize(WIDE)
        assert self.js("""(() => {
          const original = window.matchMedia.bind(window);
          window.matchMedia = q => original(q === '(prefers-reduced-motion: reduce)' ? '(min-width: 0px)' : q);
          return true;
        })()""")
        self.trace("16-reduced-open", "static-open", "keydown", lambda: self.key("Meta+p"))
        self.assert_box(TARGET, "reduced-palette")
        self.focused("reduced-commands", "Search actions…")
        self.trace("17-reduced-close", "static-close", "keydown", lambda: self.key("Escape"))
        self.body("reduced-escape")
        self.receipts["reduced-motion"] = {"preference": "simulated matchMedia reduce"}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--daemon", type=Path, required=True)
    parser.add_argument("--bundle", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    run = NavigationReplay(parser.parse_args())
    try:
        run.run()
    finally:
        run.close()
    print("O01/O02 CanvasKit focus, actions, IME and viewport checks passed", flush=True)


if __name__ == "__main__":
    main()
