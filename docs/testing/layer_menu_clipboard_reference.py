#!/usr/bin/env python3
"""Measure ordinary Copy and Paste in disposable offline Pen drafts."""

import argparse
from pathlib import Path
import time

from goodies_asset_center_replay import until
from layer_copy_feedback_reference import NARROW, WIDE
from layer_copy_html_probe import own_text
from layer_menu_order_reference import MenuReference, SNAPSHOT

STATE = r"""(() => {
  const a=window.r45={events:[]};
  const visible=e=>e.getBoundingClientRect().height>0&&e.getBoundingClientRect().width>0;
  const active=()=>{const e=document.activeElement;return {tag:e?.tagName,title:e?.title,
    text:e?.textContent?.trim()?.slice(0,70),label:e?.ariaLabel,parent:e?.parentElement?.ariaLabel,
    role:e?.getAttribute('role'),nearestRole:e?.parentElement?.getAttribute('role')};};
  a.sample=()=>({at:performance.now(),focus:r40.frame().focus,
    active:active(),
    rows:[...document.querySelectorAll('[role=treeitem]')].map(e=>({name:e.ariaLabel,
      selected:e.ariaSelected,level:e.getAttribute('aria-level'),id:e.id,active:e===document.activeElement})),
    fields:[...document.querySelectorAll('input')].filter(visible).map(e=>({value:e.value,
      label:e.ariaLabel,title:e.title,placeholder:e.placeholder,
      near:e.parentElement?.parentElement?.innerText?.trim()?.slice(0,56)})),
    toasts:[...document.querySelectorAll('[data-sonner-toast] [data-title]')].map(e=>e.textContent)});
  for(const type of ['copy','paste']) document.addEventListener(type,e=>{
    if(e.isTrusted) a.events.push({type,at:performance.now(),types:[...e.clipboardData.types]});
  },true);
  return true;
})()"""


class ClipboardReference(MenuReference):
    def sample(self):
        return self.js("r45.sample()")

    def build(self, nested):
        self.prepare()
        assert self.js(SNAPSHOT) and self.js(STATE)
        if nested:
            self.click(self.point("button","Frame"))
            self.draw_rect([515,212],[1014,608])
            self.row("Frame")
        self.draw(True,[540,252],[738,385])
        self.row("Rectangle")
        time.sleep(.2)
        self.draw(False,[610,287],[800,420])
        time.sleep(.24)
        if not self.find("[role=treeitem]","Ellipse"):
            # Selecting the primitive can leave the Select tool active on
            # some mounts. Use the now-visible main Ellipse tool explicitly.
            self.click(self.point("button","Ellipse"))
            time.sleep(.2)
            self.draw_rect([770,287],[920,420])
        self.row("Ellipse")
        rows=self.sample()["rows"]
        want=[("Frame 1","1"),("Ellipse","2"),("Rectangle","2")] if nested else [
            ("Ellipse","1"),("Rectangle","1")]
        assert [(r["name"],r["level"]) for r in rows]==want,rows

    def select_row(self, label):
        self.click(self.row(label))
        until(self.selected,lambda rows:rows==[label],"scratch layer selection did not land")
        return self.sample()

    def invoke(self, title, by_key):
        if by_key:
            return self.choose(title,True)
        return self.choose(title,False)

    def run_case(self, env, nested, by_key, rectangle_source=False):
        self.build(nested)
        self.action("resize",env)
        until(lambda:self.js("[innerWidth,innerHeight,devicePixelRatio]"),
              lambda r:r==[env["w"],env["h"],env["dpr"]],"wrong viewport")
        source, anchor=("Ellipse","Rectangle") if by_key and not rectangle_source else ("Rectangle","Ellipse")
        first=self.select_row(source)
        self.open_for(source)
        time.sleep(.2)
        before=self.js("r40.menu()")
        self.snapshot("copy-menu")
        index=self.js("htmlClipboardAudit.writes.length")
        copy=self.invoke("Copy",by_key)
        copied=self.sample()
        writes=self.js("htmlClipboardAudit.writes")
        result={"viewport":env,"before":first,"menu":before,"copyTrace":copy,"copied":copied,
                "writes":writes}
        self.save(result)
        if len(writes)>index and writes[index]["status"]=="written":
            receipt,_=own_text(self.js,self.out,"normal-copy",index)
            result["ordinaryClipboard"]=receipt
        target=self.select_row(anchor)
        self.open_for(anchor)
        time.sleep(.2)
        self.snapshot("paste-menu")
        paste=self.invoke("Paste",not by_key)
        pasted=until(self.sample,lambda s:len(s["rows"])==len(first["rows"])+1,
                     "Paste did not insert the copied scratch layer")
        result.update(target=target,pasteTrace=paste,pasted=pasted,events=self.js("r45.events"))
        self.snapshot("paste-after")
        self.save(result)
        # After the first insertion the exact same anchor is not the front
        # layer. Repeat to distinguish relative placement from a z-order jump.
        self.open_for(anchor)
        time.sleep(.2)
        second=self.invoke("Paste",by_key)
        repeated=until(self.sample,lambda s:len(s["rows"])==len(first["rows"])+2,
                       "Second paste did not insert a fresh layer")
        result.update(repeatTrace=second,repeated=repeated)
        self.snapshot("paste-again")
        self.save(result)
        # Use the now-selected pasted row without confusing it with the original.
        # This runs after normal Paste because Copy as writes a different payload.
        selected=next(r for r in self.js("r40.rows()") if r["selected"]=="true")
        x,y,w,h=selected["box"]
        self.click([x+180,y+h/2],"right")
        self.navigate_html()
        for _ in range(4):
            if self.focus()["text"].startswith("Copy as SVG"):
                break
            self.action("key","ArrowDown")
        svg=self.focus()["text"]
        if svg.startswith("Copy as SVG"):
            svg_index=self.js("htmlClipboardAudit.writes.length")
            self.action("key","Enter")
            result["exportClipboard"],_=own_text(self.js,self.out,"copy-as-svg",svg_index)
        self.save(result)
        print(env["w"],"nested" if nested else "root",[r["name"] for r in pasted["rows"]],
              repeated["focus"],flush=True)


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("out",type=Path)
    cli.add_argument("--case",choices=("root-wide","root-narrow","nested-wide","nested-narrow"))
    cli.add_argument("--rectangle-source",action="store_true")
    args=cli.parse_args()
    for nested in (False,True):
        for env,mode in ((WIDE,"wide"),(NARROW,"narrow")):
            key=("nested" if nested else "root")+"-"+mode
            if args.case and args.case!=key:
                continue
            replay=ClipboardReference(args.out/key,2)
            try:
                replay.run_case(env,nested,mode=="narrow",args.rectangle_source)
            except Exception:
                replay.snapshot("failure")
                raise
            finally:
                replay.close()
