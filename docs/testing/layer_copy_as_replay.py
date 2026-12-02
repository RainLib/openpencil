#!/usr/bin/env python3
"""Replay the Layers Copy as submenu through real CanvasKit in private Chromium."""

import argparse
import json
from pathlib import Path
import shutil
import xml.etree.ElementTree as ET

from editor_menus_replay import MenusReplay, NARROW, WIDE
from editor_navigation_replay import all_nodes
from goodies_asset_center_replay import ROOT, preview_pixels, until


PARENT, CHILD, SVG, PNG, HTML, JSON, TAILWIND = 71_003, 71_270, 71_271, 71_272, 71_273, 71_274, 71_275
OPENER, GOODIES, DIALOG = 71_201, 42_100, 42_101
LAYER_ACTIONS, ACTIONS_CHILD = 71_263, 71_280
FLIP = {**NARROW,"w":520}

PROBE = r"""(() => {
  const audit = window.r18 = {writes:[],trace:null};
  const get = id => document.querySelector(`[data-op-a11y-id="${id}"]`);
  const box = id => {
    const b = get(id)?.dataset.opBounds?.split(',').map(Number);
    return b ? [b[0],b[1],b[2]-b[0],b[3]-b[1]] : null;
  };
  const active = () => document.activeElement?.dataset.opA11yId || document.activeElement?.id;
  const snapshot = () => ({parent:box(71003),child:box(71270),opener:box(71201),svg:box(71271),png:box(71272),html:box(71273),json:box(71274),tailwind:box(71275),
    focus:active(),expanded:get(71201)?.getAttribute('aria-expanded')});
  audit.arm = name => {
    const trace = audit.trace = {before:snapshot(),frames:[],done:false,input:null};
    const start = e => {
      if (!e.isTrusted) return;
      window.removeEventListener(name,start,true);
      trace.input = {type:e.type,key:e.key,x:e.clientX,y:e.clientY,trusted:e.isTrusted};
      const t0=performance.now();
      const tick=()=>{
        const at=performance.now()-t0;
        trace.frames.push({at,...snapshot()});
        if(at<480) requestAnimationFrame(tick); else trace.done=true;
      };
      requestAnimationFrame(tick);
    };
    window.addEventListener(name,start,true);
  };
  // Observe, then forward the actual browser clipboard operation. No payload
  // is read until this page's own clicked shape has successfully been written.
  const write=Clipboard.prototype.writeText;
  Clipboard.prototype.writeText=function(text) {
    const row={origin:location.origin,bytes:new TextEncoder().encode(text).length,
      active:navigator.userActivation.isActive,status:'pending'};
    audit.writes.push(row);
    return write.call(this,text).then(value=>{
      row.status='written'; return value;
    },error=>{
      row.status=error.name; throw error;
    });
  };
  return true;
})()"""


def box(ui, ident):
    return ui["ids"].get(str(ident),{}).get("box")


def labeled(ui, role, label):
    return next((ident for ident,row in ui["ids"].items()
                 if row["role"]==role and row["name"]==label),None)


def center(rect):
    x,y,w,h=rect
    return x+w/2,y+h/2


def is_blue(path, rect):
    x,y,w,h=rect
    x,y=round(x+w*.68),round(y+h*.5)
    return tuple(preview_pixels(path,(x,y,x+1,y+1))[:3])==(59,130,246)


def svg_shape(text):
    root=ET.fromstring(text)
    assert root.tag=="{http://www.w3.org/2000/svg}svg"
    x,y,w,h=map(float,root.attrib["viewBox"].split())
    assert (w,h)==(220,120) and x>=58 and y==80, root.attrib
    ids={node.attrib.get("id") for node in root.iter()}
    assert "square-card" in ids and "accent-card" not in ids and "board-2" not in ids
    assert any(node.get("width")=="220" and node.get("height")=="120"
               for node in root.iter("{http://www.w3.org/2000/svg}rect")), text


class CopyReplay(MenusReplay):
    def wait_id(self, ident):
        return until(self.ui, lambda u:box(u,ident), f"{ident} did not render")

    def gone(self, ident):
        return until(self.ui,lambda u:box(u,ident) is None,f"{ident} did not close")

    def focus(self, ident):
        return until(self.ui,lambda u:u["focusId"]==str(ident),f"focus did not return to {ident}")

    def focus_parent_item(self, ident):
        visited=[]
        for _ in range(16):
            active=self.ui()["focusId"]
            visited.append(active)
            if active==str(ident):
                return
            self.key("ArrowDown")
            self.js("new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(()=>done(true))))")
        raise AssertionError((ident,visited))

    def focus_svg_after_open(self):
        self.wait_id(SVG)
        self.key("End")
        return self.focus(SVG)

    def right(self,x,y):
        self.move(x,y)
        self.browser("right")

    def root(self,row):
        _,y=center(box(self.ui(),row))
        self.right(199,y)
        return until(self.ui,lambda u:box(u,PARENT) and box(u,PARENT)[2]==176.4375,"parent never settled")

    def open_layer_actions(self):
        self.click_id(LAYER_ACTIONS)
        return until(self.ui, lambda u: box(u, ACTIONS_CHILD) and box(u, ACTIONS_CHILD)[2] > 160.4,
                     "Layer actions submenu did not settle")

    def record(self,event,action):
        self.js(f"(r18.arm({json.dumps(event)}),true)")
        action()
        trace=until(lambda:self.js("r18.trace.done ? r18.trace : null"),bool,f"no trusted {event} trace")
        assert trace["input"]["trusted"]
        return trace

    def confirmed_svg(self,name, count):
        writes=until(lambda:self.js("r18.writes"),lambda w:len(w)==count and w[-1]["status"]!="pending",
                     "real browser clipboard write was not resolved")
        assert writes[-1]["status"]=="written" and writes[-1]["bytes"]>80,writes
        assert writes[-1]["origin"]==self.url.rstrip("/"),writes
        # Only read this origin after its explicit write succeeded.
        text=self.js("navigator.clipboard.readText()")
        svg_shape(text)
        (self.output/f"{name}.svg").write_text(text)
        self.gone(PARENT)
        return writes[-1]

    def prepare(self):
        work=self.output/"fixture.op"
        shutil.copyfile(ROOT/"docs/testing/fixtures/editor-ux-pair.op",work)
        self.launch("r18",work)
        self.js("(localStorage.setItem('openpencil-rust-web-settings::anon',"
                "'{\"version\":1,\"locale\":\"en-US\"}'),true)")
        self.input("goto","--url",self.url)
        until(self.ui,lambda u:labeled(u,"treeitem","Rectangle"),"actual Layers tree did not mount")
        self.browser("clipboard-read-permission")
        assert self.js(PROBE)

    def scenario(self, env, count):
        w=env["w"]
        self.resize(env)
        base=self.document()
        ui=self.ui()
        row=labeled(ui,"treeitem","Rectangle")
        assert row
        # Select and make one real edit before copying so Undo can prove
        # the clipboard action did not add a history entry.
        self.click_id(row)
        until(self.ui,lambda u:u["ids"][row]["selected"]=="true","selection not set")
        old_x=next(n["x"] for n in all_nodes(base) if n["id"]=="square-card")
        self.key("ArrowRight")
        edited=until(self.document,lambda d:any(n["id"]=="square-card" and n["x"]>old_x for n in all_nodes(d)),
                     "real prior nudge did not land")
        root=self.root(row)
        self.shot(f"{w}-parent",env)
        opening=self.record("pointermove",lambda:self.move(*center(box(root,OPENER))))
        final=opening["frames"][-1]
        t0=next(f["at"] for f in opening["frames"] if f["child"] is not None)
        assert 75<=t0<=240, t0
        cp=final["child"]
        expected_height=36+28*sum(final[k] is not None for k in ("html","tailwind","json","png"))
        assert abs(cp[2]-160.445)<.025 and cp[3]==expected_height and abs(cp[1]-box(root,OPENER)[1])<.025,final
        assert abs(cp[0]-box(root,PARENT)[0]-box(root,PARENT)[2]-4)<.025, final
        assert sum(f["child"] is not None and f["child"][2]<cp[2]-.08 for f in opening["frames"])>=2
        assert final["focus"]==str(OPENER) and final["expanded"]=="true",final
        opened=self.shot(f"{w}-hover-opener",env)
        assert is_blue(opened,final["opener"]), opened
        self.move(*center(final["svg"]))
        self.focus(SVG)
        svg_focus=self.shot(f"{w}-child",env)
        assert is_blue(svg_focus,final["svg"]) and not is_blue(svg_focus,final["opener"]), svg_focus
        child_escape=self.record("keydown",lambda:self.key("Escape"))
        assert child_escape["frames"][-1]["child"] is None
        assert all(f["parent"] is not None and f["focus"]==str(OPENER) for f in child_escape["frames"][1:])
        assert any(f["child"] and f["child"][2]<cp[2]-.08 for f in child_escape["frames"])
        self.shot(f"{w}-child-escape",env)

        self.key("ArrowRight")
        self.focus_svg_after_open()
        self.key("ArrowLeft")
        self.gone(CHILD)
        self.focus(OPENER)
        self.key("Escape")
        self.gone(PARENT)
        self.focus(row)
        self.shot(f"{w}-parent-escape",env)

        root=self.root(row)
        self.click_id(OPENER)
        until(self.ui,lambda u:box(u,CHILD) and abs(box(u,CHILD)[2]-cp[2])<.002,"child before sibling move")
        sibling=labeled(root,"menuitem","Bring to Front")
        leave=self.record("pointermove",lambda:self.move(*center(box(root,sibling))))
        assert leave["frames"][-1]["child"] is None and leave["frames"][-1]["focus"]==sibling
        assert any(f["child"] and f["child"][2]<cp[2]-.08 for f in leave["frames"])
        self.key("Escape")
        self.gone(PARENT)

        root=self.root(row)
        self.click_id(OPENER)
        self.wait_id(SVG)
        outside=self.record("mousedown",lambda:self.click(w-32,env["h"]-96))
        assert outside["frames"][-1]["parent"] is None and outside["frames"][-1]["child"] is None
        assert self.ui()["ids"][row]["selected"]=="true"

        self.root(row)
        self.click_id(OPENER)
        self.wait_id(SVG)
        self.click_id(SVG)
        action=self.confirmed_svg(f"{w}-pointer",count+1)
        self.focus(row)
        assert self.document()==edited
        assert self.ui()["ids"][row]["selected"]=="true"

        self.root(row)
        self.focus_parent_item(OPENER)
        self.key("ArrowRight")
        self.focus_svg_after_open()
        self.key("Enter")
        keyboard=self.confirmed_svg(f"{w}-keyboard",count+2)
        self.focus(row)
        assert self.document()==edited

        self.browser("media-motion",True)
        until(lambda:self.js("matchMedia('(prefers-reduced-motion: reduce)').matches"),bool,"reduced media missing")
        self.root(row)
        # Invoke the actual semantic bridge, backed by the user activation
        # from the trusted pointer that moved to the disclosure.
        self.move(*center(box(self.ui(),OPENER)))
        self.input("mouse","down","--button","left")
        self.input("mouse","up","--button","left")
        self.focus(OPENER)
        self.key("ArrowLeft")
        self.gone(CHILD)
        reduced=self.record("keydown",lambda:self.key("ArrowRight"))
        assert all(f["child"] is None or f["child"][2]==cp[2] for f in reduced["frames"])
        self.key("Escape")
        self.gone(CHILD)
        self.js("(document.querySelector('[data-op-a11y-id=\"71201\"]').click(),true)")
        self.focus_svg_after_open()
        self.js("(document.querySelector('[data-op-a11y-id=\"71271\"]').click(),true)")
        semantic=self.confirmed_svg(f"{w}-semantic",count+3)
        assert self.document()==edited
        self.key("Meta+z")
        until(self.document,lambda d:d==base,"one Undo must restore the pre-copy geometry")
        _,y=center(box(self.ui(),row))
        self.click_id(GOODIES)
        self.wait_id(DIALOG)
        self.right(199,y)
        assert box(self.ui(),PARENT) is None and box(self.ui(),CHILD) is None
        if box(self.ui(),DIALOG):
            self.key("Escape")
            self.gone(DIALOG)
        self.browser("media-motion",False)
        self.receipts[str(w)]={"viewport":env,"open":opening,"childEscape":child_escape,"outside":outside,
            "hoverSibling":leave,"reduced":reduced,"pointer":action,"keyboard":keyboard,
            "semantic":semantic,"oneUndo":True,"modalBlocksContext":True}

    def collision_and_empty(self):
        self.resize(FLIP)
        row=labeled(self.ui(),"treeitem","Rectangle")
        until(self.ui,lambda u:u["ids"][row]["selected"]!="true","no-selection state")
        self.right(464,645)
        assert box(self.ui(),PARENT) is None and box(self.ui(),CHILD) is None
        root=self.root(row)
        assert root["ids"][row]["selected"]=="true"
        self.click_id(OPENER)
        u=until(self.ui,lambda u:box(u,CHILD) and box(u,CHILD)[2]>160.44,"flipped child did not settle")
        x,y,w,h=box(u,CHILD)
        px=box(u,PARENT)[0]
        assert x>=8 and px-(x+w)>3.9 and x+w<=FLIP["w"]-8
        self.shot("520-flipped",FLIP)
        self.receipts["flip"]={"root":box(u,PARENT),"child":[x,y,w,h],"viewport":FLIP,"unselectedRight":True}
        self.key("Escape")
        self.gone(CHILD)
        self.key("Escape")
        self.gone(PARENT)

    def run(self):
        self.prepare()
        self.collision_and_empty()
        for i, env in enumerate([WIDE,NARROW]):
            self.scenario(env,3*i)
            print(f"PASS {env['w']}x{env['h']} DPR2 hover, keyboard, a11y, real SVG and Undo",flush=True)


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--daemon",type=Path,required=True)
    cli.add_argument("--bundle",type=Path,required=True)
    cli.add_argument("--out",type=Path,required=True)
    cli.set_defaults(headless=True)
    replay=CopyReplay(cli.parse_args())
    try:
        replay.run()
    finally:
        replay.close()
