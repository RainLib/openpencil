#!/usr/bin/env python3
"""Record the public Layers menu in a fresh anonymous, offline Pen draft."""

import argparse
import json
from pathlib import Path
import time

from goodies_asset_center_replay import until
from layer_copy_feedback_reference import FeedbackReference, NARROW, WIDE
from layer_copy_html_probe import own_text

SNAPSHOT = r"""(() => {
  const menus=()=>[...document.querySelectorAll('[role=menu]')];
  const focus=e=>({role:e?.getAttribute?.('role'),name:e?.getAttribute?.('aria-label'),
    item:e?.matches?.('[role=menuitem]')?e.textContent.trim():null,tag:e?.tagName});
  const rect=e=>{const {x,y,width,height}=e.getBoundingClientRect();return [x,y,width,height];};
  const rows=()=>[...document.querySelectorAll('[role=treeitem]')].map(e=>({
    name:e.ariaLabel,selected:e.ariaSelected,level:e.getAttribute('aria-level'),tab:e.tabIndex,box:rect(e)}));
  const frame=()=>({at:performance.now(),focus:focus(document.activeElement),
    menus:menus().filter(e=>e.dataset.state!=='closed').length,rows:rows().map(e=>e.name)});
  const a=window.r40={frame,rows};
  a.menu=()=>menus().map(e=>({box:rect(e),focus:focus(document.activeElement),
    rows:[...e.children].map(c=>({role:c.getAttribute('role'),text:c.textContent.trim(),
      disabled:c.hasAttribute('data-disabled')||c.ariaDisabled==='true',
      class:c.className,box:rect(c),border:getComputedStyle(c).borderTopWidth}))}));
  a.arm=(type)=>{
    const events=[], frames=[];
    const onFocus=e=>events.push({type:e.type, at:performance.now(),target:focus(e.target),
        from:focus(e.relatedTarget),isTrusted:e.isTrusted});
    const start=e=>{
      if(!e.isTrusted) return;
      document.removeEventListener(type,start,true);
      a.log={at:performance.now(),event:{type:e.type,key:e.key,button:e.button},events,frames,done:false};
      for(const type of ['focusin','focusout']) document.addEventListener(type,onFocus,true);
      frames.push(frame());
      const sample=()=>{
        frames.push(frame());
        if(performance.now()-a.log.at<560) requestAnimationFrame(sample);
        else {
          a.log.done=true;
          for(const type of ['focusin','focusout']) document.removeEventListener(type,onFocus,true);
        }
      };
      requestAnimationFrame(sample);
    };
    document.addEventListener(type,start,true);
    return true;
  };
  return true;
})()"""


class MenuReference(FeedbackReference):
    def record(self, event, drive):
        assert self.js(f"r40.arm({json.dumps(event)})")
        drive()
        return until(lambda:self.js("r40.log?.done ? r40.log : null"), bool, event+" not sampled")

    def choose(self, label, keyboard):
        if keyboard:
            for _ in range(25):
                if self.focus()["text"].startswith(label):
                    break
                self.action("key", "ArrowDown")
            assert self.focus()["text"].startswith(label), self.focus()
            return self.record("keydown",lambda:self.action("key","Enter"))
        return self.record("pointerdown",lambda:self.click(self.point("[role=menuitem]",label)))

    def width(self, env):
        self.action("resize",env)
        until(lambda:self.js("[innerWidth,innerHeight,devicePixelRatio]"),
              lambda v:v==[env["w"],env["h"],env["dpr"]],"viewport did not settle")
        tag=str(env["w"])
        start=self.js("r40.rows()")
        self.open_for("Rectangle")
        time.sleep(.22)
        menu=self.js("r40.menu()")
        self.snapshot(tag+"-parent")
        parent_escape=self.record("keydown",lambda:self.action("key","Escape"))
        self.open("Copy as SVG","keyboard")
        time.sleep(.2)
        child_escape=self.record("keydown",lambda:self.action("key","Escape"))
        self.snapshot(tag+"-after-child-esc")
        second_escape=self.record("keydown",lambda:self.action("key","Escape"))
        results={"initial":start,"parent":menu,"directEsc":parent_escape,
                 "childEsc":child_escape,"secondEsc":second_escape,"copy":{}}
        for mode in ("pointer","keyboard"):
            self.open("Copy as SVG",mode)
            time.sleep(.2)
            ix=self.js("htmlClipboardAudit.writes.length")
            ev="pointerdown" if mode=="pointer" else "keydown"
            trace=self.record(ev,lambda:self.activate("Copy as SVG",mode))
            receipt,value=own_text(self.js,self.out,f"{tag}-{mode}-svg",ix)
            assert "<svg" in value["text/plain"] and receipt["actualMime"]==["text/plain"]
            self.snapshot(f"{tag}-after-{mode}-copy")
            results["copy"][mode]={"focus":trace,"clipboard":receipt}
        return results

    def stacking(self, env, name=None):
        self.action("resize",env)
        time.sleep(.25)
        tag=name or str(env["w"])
        before=self.js("r40.rows()")
        self.open_for("Rectangle")
        time.sleep(.22)
        front=self.choose("Bring to Front",False)
        end_front=self.js("r40.rows()")
        self.snapshot(tag+"-front-after")
        self.open_for("Rectangle")
        time.sleep(.22)
        front_edge=self.js("r40.menu()")
        self.snapshot(tag+"-front-parent")
        no_op_front=self.choose("Bring to Front",True)
        assert [r["name"] for r in self.js("r40.rows()")]==[r["name"] for r in end_front]
        self.open_for("Rectangle")
        time.sleep(.22)
        back=self.choose("Send to Back",True)
        end_back=self.js("r40.rows()")
        self.snapshot(tag+"-back-after")
        self.open_for("Rectangle")
        time.sleep(.22)
        back_edge=self.js("r40.menu()")
        self.snapshot(tag+"-back-parent")
        no_op_back=self.choose("Send to Back",False)
        assert [r["name"] for r in self.js("r40.rows()")]==[r["name"] for r in end_back]
        return {"before":before,"front":front,"afterFront":end_front,"frontParent":front_edge,
                "back":back,"afterBack":end_back,"backParent":back_edge,
                "frontEdgeActivation":no_op_front,"backEdgeActivation":no_op_back}

    def nested(self):
        self.prepare()
        assert self.js(SNAPSHOT)
        self.click(self.point("button","Frame"))
        self.draw_rect([515,212],[1014,608])
        self.row("Frame")
        self.draw(True,[540,252],[738,385])
        self.row("Rectangle")
        self.draw(False,[610,287],[800,420])
        self.row("Ellipse")
        before=self.js("r40.rows()")
        self.snapshot("nested-group")
        assert [(r["name"],r["level"]) for r in before]==[
            ("Frame 1","1"),("Ellipse","2"),("Rectangle","2")],before
        order=self.stacking(WIDE,"nested")
        assert [r["name"] for r in order["afterFront"]]==["Frame 1","Rectangle","Ellipse"]
        self.save({"nested":order})
        print("1298 nested sibling stacking and boundary menus",flush=True)

    def run(self):
        self.prepare()
        assert self.js(SNAPSHOT)
        self.draw(True,[535,213],[715,347])
        self.row("Rectangle")
        report={}
        for env in (WIDE,NARROW):
            report[str(env["w"])]={"env":env,"single":self.width(env)}
            self.save(report)
            print(env["w"],"single pointer/keyboard copy and Esc",flush=True)
        self.action("resize",WIDE)
        self.draw(False,[604,285],[780,405])
        self.row("Ellipse")
        # Reset the active tool with the real toolbar before drawing a frame.
        self.click(self.point("button","Frame"))
        self.draw_rect([546,247],[673,379])
        self.row("Frame")
        for env in (WIDE,NARROW):
            report[str(env["w"])]["stacking"]=self.stacking(env)
            self.save(report)
            print(env["w"],"stacking actions and boundary menus",flush=True)
        report["rowEnter"]=self.record("keydown",lambda:self.action("key","Enter"))
        self.save(report)


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out",type=Path)
    output=parser.parse_args().out
    run=MenuReference(output,2)
    try:
        run.run()
    finally:
        run.close()
    run=MenuReference(output/"nested",2)
    try:
        run.nested()
    finally:
        run.close()
