#!/usr/bin/env python3
"""Observe Layers parent menus in fresh, anonymous, offline Pen drafts."""

import argparse
import base64
import json
from pathlib import Path
import re
import time

from goodies_asset_center_replay import until
from layer_copy_html_probe import own_text
from layer_menu_clipboard_reference import STATE
from layer_menu_order_reference import SNAPSHOT
from layer_paste_container_reference import ContainerReference, hierarchy
from layer_paste_replace_reference import DESIGN

OBSERVE = r"""(() => {
  const a=window.r61={};
  const rect=e=>{const b=e.getBoundingClientRect();return [b.x,b.y,b.width,b.height];};
  const style=e=>{const s=getComputedStyle(e);return Object.fromEntries([
    'backgroundColor','color','borderColor','borderRadius','borderWidth','boxShadow','padding',
    'fontSize','fontFamily','lineHeight','fontWeight','opacity','transform','scale','transformOrigin',
    'transitionProperty','transitionDuration','transitionTimingFunction','pointerEvents',
  ].map(k=>[k,s[k]]));};
  const active=()=>{const e=document.activeElement;return {tag:e?.tagName,
    role:e?.getAttribute('role'),label:e?.ariaLabel,text:e?.textContent?.trim()?.slice(0,85)};};
  const animations=e=>e.getAnimations().map(a=>({timing:a.effect.getTiming(),keys:a.effect.getKeyframes()}));
  const row=e=>({role:e.getAttribute('role'),label:e.ariaLabel,text:e.textContent.trim(),box:rect(e),
    disabled:e.hasAttribute('data-disabled')||e.ariaDisabled==='true', dataState:e.dataset.state, checked:e.ariaChecked,
    highlighted:e.hasAttribute('data-highlighted'),hover:e.matches(':hover'),pressed:e.matches(':active'),
    selected:e.ariaSelected,classes:e.className,style:style(e),visual:[...e.children].slice(0,3)
      .map(c=>({tag:c.tagName,text:c.textContent.trim(),box:rect(c),style:style(c)}))});
  a.read=()=>({at:performance.now(),focus:active(),viewport:[innerWidth,innerHeight,devicePixelRatio],
    selected:[...document.querySelectorAll('[role=treeitem][aria-selected=true]')].map(row),
    roots:[...document.querySelectorAll('[role=menu]')].map(e=>({box:rect(e),state:e.dataset.state,
      side:e.dataset.side,align:e.dataset.align,style:style(e),motion:animations(e),
      rows:[...e.children].map(row)}))});
  a.arm=(event)=>{
    const log=a.log={before:a.read(),frames:[],input:null,done:false};
    const start=e=>{
      if(!e.isTrusted) return;
      document.removeEventListener(event,start,true);
      const t=performance.now();
      log.input={type:e.type,button:e.button,key:e.key,x:e.clientX,y:e.clientY,at:t,trusted:e.isTrusted};
      const measure=()=>{
        const n=performance.now();
        const menus=[...document.querySelectorAll('[role=menu]')].map(x=>({box:rect(x),state:x.dataset.state,
          side:x.dataset.side,opacity:getComputedStyle(x).opacity,scale:getComputedStyle(x).scale,
          motion:animations(x)}));
        log.frames.push({at:n-t,focus:active(),menus});
        if(n-t<410) requestAnimationFrame(measure); else log.done=true;
      };
      requestAnimationFrame(measure);
    };
    document.addEventListener(event,start,true);
    return true;
  };
  return true;
})()"""


class LayerParentReference(ContainerReference):
    def setup(self):
        self.prepare()
        assert all(self.js(x) for x in (SNAPSHOT, STATE, OBSERVE))
        self.report = {"shapes": {}, "cases": {}, "actions": {}}
        for entry in DESIGN:
            self.draw_named(*entry)
        self.action("resize", self.env)
        until(lambda: self.js("[innerWidth,innerHeight,devicePixelRatio]"),
              lambda v: v == list(self.env.values()), "measurement viewport missed")
        self.report["viewport"] = self.env
        self.report["outline"] = hierarchy(self.sample())

    def observe(self):
        return self.js("r61.read()")

    def observe_action(self, event, start):
        assert self.js(f"r61.arm({json.dumps(event)})")
        start()
        return until(lambda: self.js("r61.log?.done ? r61.log : null"), bool, event)

    def at(self, name, x):
        point = [x, self.row(name)[1]]
        return self.observe_action("contextmenu", lambda: self.click(point, "right"))

    def single(self, tag, name, x):
        self.select_row(name)
        sample = {"open": self.at(name, x), "steady": self.observe()}
        assert len(sample["steady"]["roots"]) == 1
        self.snapshot(tag + "-menu")
        self.report["cases"][tag] = sample
        self.save(self.report)
        return sample

    def close_root(self):
        return self.observe_action("keydown", lambda: self.action("key", "Escape"))

    def focus_item(self, label):
        for _ in range(28):
            if self.focus()["text"].startswith(label):
                return
            self.action("key", "ArrowDown")
        raise AssertionError((label, self.focus()))

    def submenu(self, label, mode):
        tag = label.lower().replace(" ", "-") + "-" + mode
        case = self.single(tag, "Nested Target", 199)
        button = self.point("[role=menuitem]", label)
        if mode == "keyboard":
            self.focus_item(label)
            trace = self.observe_action("keydown", lambda: self.action("key", "ArrowRight"))
        else:
            trace = self.observe_action("pointermove", lambda: self.action("move", button))
        result = self.observe()
        case.update(childOpen=trace, childSteady=result)
        self.snapshot(tag + "-open")
        if len(result["roots"]) > 1:
            case["childEsc"] = self.close_root()
            assert len(self.observe()["roots"]) == 1
            self.snapshot(tag + "-back")
        case["parentEsc"] = self.close_root()
        assert not self.observe()["roots"]
        self.save(self.report)
        print(tag, [r["text"] for m in result["roots"][1:] for r in m["rows"]], flush=True)

    def multi(self, kind="Nested"):
        a, b = kind + " Source", kind + " Target"
        self.select_row(a)
        self.click(self.row(b), modifiers=8)
        until(self.selected, lambda s: set(s) == {a, b}, "missing shift-click cohort")
        opened = self.at(b, 199)
        steady = self.observe()
        assert {r["label"] for r in steady["selected"]} == {a, b}
        key = "multi-" + kind.lower()
        self.snapshot(key + "-menu")
        tag = "Group selection"
        # This is a real multi-layer mutation, not a fabricated menu state.
        before = self.outline()
        action = self.choose(tag, True)
        after = self.outline()
        self.snapshot(key + "-group")
        self.action("key", "Meta+z")
        until(self.outline, lambda o: o == before, "one Undo did not restore the original outline")
        assert after != before
        self.report["cases"][key] = {"open": opened, "steady": steady, "group": action,
                                     "before": before, "after": after, "undo": True}
        self.save(self.report)

    def bottom(self):
        # Create enough ordinary layers to place the original root source
        # against the real scroll boundary of Layers at either width.
        self.action("resize", {"w": 1298, "h": 1029, "dpr": 2})
        for n in range(20):
            self.draw_named(f"Bottom ruler {n+1}", "Rectangle", (790 + n * 6, 280), (793 + n * 6, 298))
        self.action("resize", self.env)
        self.action("move", [140, self.env["h"] - 190])
        self.action("wheel", 750)
        time.sleep(.4)
        case = self.single("near-bottom", "Root Source", 310)
        case["esc"] = self.close_root()
        self.save(self.report)

    def run(self):
        self.setup()
        for name, x in (("center", 199), ("left", 83), ("right", 315)):
            case = self.single(name, "Nested Target", x)
            p = self.point("[role=menuitem]", "Bring to Front")
            self.action("move", p)
            case["hover"] = self.observe()
            self.snapshot(name + "-hover")
            case["esc"] = self.close_root()
            self.save(self.report)
        for label in ("Settings", "Copy as"):
            for mode in ("pointer", "keyboard"):
                self.submenu(label, mode)
        self.multi()
        self.multi("Root")
        self.bottom()

    def node_receipt(self, tag):
        row, = [r for r in self.js("r40.rows()") if r["selected"] == "true"]
        x, y, w, h = row["box"]
        self.click([x + w * .6, y + h / 2], "right")
        index = self.js("htmlClipboardAudit.writes.length")
        self.choose("Copy", False)
        receipt, payload = own_text(self.js, self.out, tag, index)
        match = re.search(r'data-pen-node-clipboard="([A-Za-z0-9+/=]+)"', payload["text/html"])
        node, = json.loads(base64.b64decode(match[1]))["remoteData"]["nodes"]
        assert payload["text/plain"] == f"Node ID: {node['id']}"
        return {"receipt": receipt, "node": node}

    def authored_action(self, name, action, tag=None):
        tag = tag or action.lower().replace(" ", "-")
        self.select_row(name)
        before = self.node_receipt(tag + "-before")
        self.single(tag, name, 199)
        p = self.point("[role=menuitem]", action)
        self.action("move", p)
        self.action("down")
        pressed = self.observe()
        if pressed["roots"]:
            self.snapshot(tag + "-pressed")
        self.action("up")
        until(self.observe, lambda s: not s["roots"], "menu action did not close")
        after = self.node_receipt(tag + "-after")
        self.snapshot(tag + "-applied")
        self.action("key", "Meta+z")
        self.select_row(name)
        undone = self.node_receipt(tag + "-undo")
        assert undone["node"] == before["node"] and after["node"] != before["node"]
        self.report["actions"][tag] = {"pressed": pressed, "before": before,
                                       "after": after, "undo": undone}
        self.save(self.report)
        print(tag, {k: v for k, v in after["node"].items() if before["node"].get(k) != v}, flush=True)

    def actions(self):
        self.setup()
        for name, action in (("Nested Target", "Flip horizontal"), ("Nested Target", "Flip vertical"),
                             ("Root Target", "Frame selection"), ("Replace Frame", "Add flex layout")):
            self.authored_action(name, action)
        self.authored_action("Replace Frame", "Flip horizontal", "frame-flip-horizontal")
        self.authored_action("Replace Frame", "Flip vertical", "frame-flip-vertical")
        self.multi("Root")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    parser.add_argument("--width", choices=("wide", "narrow"), required=True)
    parser.add_argument("--actions-only", action="store_true")
    args = parser.parse_args()
    probe = LayerParentReference(args.out, args.width == "narrow")
    try:
        probe.actions() if args.actions_only else probe.run()
    except Exception:
        probe.snapshot("failure")
        raise
    finally:
        probe.close()
