#!/usr/bin/env python3
"""Measure the public Pen success notification in a disposable offline draft."""

import argparse
import json
from pathlib import Path
import time

from goodies_asset_center_replay import until
from layer_copy_html_probe import own_text
from layer_copy_html_reference import NARROW, Reference
from png_clipboard_probe import PROBE as PNG_PROBE, own_png

LABELS = ["Copy as HTML + CSS", "Copy as HTML + Tailwind", "Copy as JSON", "Copy as PNG", "Copy as SVG"]
FORMATS = ["html", "tailwind", "json", "png", "svg"]
RECEIPTS = ["Copied as HTML", "Copied as Tailwind", "Copied as JSON", "Copied as PNG", "Copied as SVG"]
WIDE = {"w": 1298, "h": 1029, "dpr": 2}
TRACE = r"""(() => {
  const audit = window.penCopyFeedback = {writes:[]};
  const rect = e => {
    const r=e?.getBoundingClientRect();
    return r && [r.x,r.y,r.width,r.height];
  };
  const css = (e,keys) => {
    const s=getComputedStyle(e);
    return Object.fromEntries(keys.map(k=>[k,s[k]]));
  };
  const focus = () => {
    const e=document.activeElement;
    return {tag:e.tagName, role:e.getAttribute('role'), label:e.getAttribute('aria-label'),
      text:e.matches('[role=menuitem]')?e.textContent.trim():'', menus:document.querySelectorAll('[role=menu]').length};
  };
  const toast = e => ({text:e.querySelector('[data-title]')?.textContent,rect:rect(e),
    ix:e.dataset.index, front:e.dataset.front, expanded:e.dataset.expanded,
    mounted:e.dataset.mounted, visible:e.dataset.visible, removed:e.dataset.removed,
    ...css(e,['opacity','transform','scale','pointerEvents']),
    transition:e.getAnimations().map(a=>({timing:a.effect.getTiming(),keys:a.effect.getKeyframes()}))});
  audit.snapshot = full => {
    const toasts=[...document.querySelectorAll('[data-sonner-toast]')].map(toast);
    const viewport=document.querySelector('[data-sonner-toaster]');
    const e=viewport?.querySelector('[data-sonner-toast]');
    const info = full && e && {
      toastCss:css(e,['borderRadius','border','boxShadow','backgroundColor','color','padding','transition','gap']),
      titleCss:css(e.querySelector('[data-title]'),['fontSize','fontWeight','lineHeight','fontFamily']),
      icon:{rect:rect(e.querySelector('[data-icon] svg')),html:e.querySelector('[data-icon] svg')?.outerHTML},
      root:{rect:rect(viewport),theme:viewport.dataset.sonnerTheme,style:viewport.getAttribute('style'),
        htmlClass:document.documentElement.className,
        ancestors:[rect(viewport.parentElement),rect(viewport.parentElement.parentElement)],
        live:viewport.parentElement.getAttribute('aria-live')},
    };
    return {at:performance.now(),focus:focus(),toasts,info};
  };
  audit.arm = event => {
    const log = audit.log = {before:audit.snapshot(false),frames:[],done:false};
    const start = e => {
      if(!e.isTrusted) return;
      document.removeEventListener(event,start,true);
      log.event={at:performance.now(),key:e.key,type:e.type,x:e.clientX,y:e.clientY};
      let exists=false;
      const frame=()=>{
        const s=audit.snapshot(false);
        log.frames.push(s);
        exists ||= s.toasts.length>0;
        if (s.at-log.event.at<6500 && (!exists || s.toasts.length)) requestAnimationFrame(frame);
        else log.done=true;
      };
      requestAnimationFrame(frame);
    };
    document.addEventListener(event,start,true);
  };
  for (const method of ['writeText','write']) {
    const original=Clipboard.prototype[method];
    Clipboard.prototype[method]=function(value){
      const write={method,started:performance.now(),status:'pending'};
      audit.writes.push(write);
      return original.call(this,value).then(result=>{
        write.status='written';write.done=performance.now();return result;
      },error=>{
        write.status=error.name;write.done=performance.now();throw error;
      });
    };
  }
  return true;
})()"""


class FeedbackReference(Reference):
    def open(self, label, mode):
        self.open_for("Rectangle")
        if mode == "pointer":
            self.action("move", self.point("[role=menuitem]", "Copy as"))
            self.point("[role=menuitem]", label)
            time.sleep(.18)
            self.action("move", self.point("[role=menuitem]", label))
        else:
            self.navigate_html()
            for _ in range(LABELS.index(label)):
                self.action("key", "ArrowDown")
        until(self.focus, lambda f:f["text"].startswith(label), "Copy as item did not receive focus")

    def activate(self, label, mode):
        if mode == "pointer":
            self.click(self.point("[role=menuitem]", label))
        else:
            self.action("key", "Enter")

    def sample(self, tag, name, mode):
        index = FORMATS.index(name)
        label, expected = LABELS[index], RECEIPTS[index]
        def found(snapshot, **fields):
            return any(t["text"] == expected and all(t[k] == v for k, v in fields.items())
                       for t in snapshot["toasts"])
        self.open(label, mode)
        before = self.menu_items()
        if name == "html":
            self.snapshot(tag + "-menus")
        audit = "pngClipboardAudit" if name == "png" else "htmlClipboardAudit"
        index = self.js(f"{audit}.writes.length")
        ack_index = self.js("penCopyFeedback.writes.length")
        event = "pointerdown" if mode == "pointer" else "keydown"
        self.js(f"(penCopyFeedback.arm({json.dumps(event)}),true)")
        self.activate(label, mode)
        initial = until(lambda:self.js("penCopyFeedback.snapshot(true)"), found,
                        f"{name} did not show a success notification")
        self.snapshot(tag + "-enter")
        if name == "png":
            receipt = own_png(self.js, self.out / f"{tag}.png", index)
        else:
            receipt, _ = own_text(self.js, self.out, tag, index)
        write = until(lambda:self.js(f"penCopyFeedback.writes[{ack_index}]"),
                      lambda w:w and w["status"]=="written","clipboard completion not sampled")
        settled = until(lambda:self.js("penCopyFeedback.snapshot(true)"),
                        lambda s:found(s, opacity="1"), "notification did not settle")
        self.snapshot(tag + "-shown")
        leaving = until(lambda:self.js("penCopyFeedback.snapshot(false)"),
                        lambda s:found(s, removed="true"), "notification did not exit", 8)
        self.snapshot(tag + "-exit")
        timeline = until(lambda:self.js("penCopyFeedback.log.done ? penCopyFeedback.log : null"),
                         bool, "notification timeline did not end", 9)
        assert not timeline["frames"][-1]["toasts"], tag
        assert self.selected() == ["Rectangle"] and settled["focus"]["menus"] == 0
        return {"mode":mode,"menus":before,"clipboard":receipt,"write":write,"initial":initial,
                "settled":settled,"exit":leaving,"timeline":timeline}

    def stack(self):
        self.open(LABELS[2], "pointer")
        before = self.js("htmlClipboardAudit.writes.length")
        self.activate(LABELS[2], "pointer")
        first, _ = own_text(self.js,self.out,"stack-json",before)
        self.open(LABELS[0], "keyboard")
        self.activate(LABELS[0], "keyboard")
        second,_ = own_text(self.js,self.out,"stack-html",before+1)
        stack = until(lambda:self.js("penCopyFeedback.snapshot(true)"),
                      lambda s:len(s["toasts"])>=2 and not any(t["transition"] for t in s["toasts"]),
                      "copy notices did not stack")
        self.snapshot("stack-collapsed")
        x,y,w,h = stack["toasts"][0]["rect"]
        self.action("move",[x+w/2,y+h/2])
        hover = until(lambda:self.js("penCopyFeedback.snapshot(true)"),
                      lambda s:s["toasts"] and s["toasts"][0]["expanded"]=="true", "stack hover did not expand")
        time.sleep(.45)
        expanded = self.js("penCopyFeedback.snapshot(true)")
        self.snapshot("stack-hover")
        time.sleep(3.8)
        held = self.js("penCopyFeedback.snapshot(false)")
        assert len(held["toasts"])==2, held
        self.action("move",[650,350])
        until(lambda:self.js("penCopyFeedback.snapshot(false)"),lambda s:not s["toasts"],"stack did not expire",8)
        return {"copies":[first,second],"collapsed":stack,"hover":hover,"expanded":expanded,"held":held}

    def light(self):
        self.click(self.point("button","Settings"))
        self.point("button","Light")
        time.sleep(.24)
        self.click(self.point("button","Light"))
        self.click(self.point("button","Close"))
        until(lambda:self.find("button","Light"),lambda p:not p,"Settings did not close")
        time.sleep(.45)
        return self.sample("light-1298-json","json","pointer")

    def run(self, light_only=False):
        self.prepare()
        assert self.js(TRACE) and self.js(PNG_PROBE)
        self.draw(True,[535,213],[715,347])
        self.row("Rectangle")
        report = {}
        if light_only:
            report["light"] = self.light()
            self.save(report)
            return
        for env in (WIDE,NARROW):
            self.action("resize",env)
            until(lambda:self.js("innerWidth"),lambda n:n==env["w"],"viewport did not resize")
            report[str(env["w"])] = {"env":env,"formats":{}}
            for i,name in enumerate(FORMATS):
                mode = "pointer" if (i+(env["w"]==820))%2==0 else "keyboard"
                tag=f"{env['w']}-{name}"
                report[str(env["w"])]["formats"][name]=self.sample(tag,name,mode)
                self.save(report)
                print(tag+" "+mode,flush=True)
        self.action("resize",WIDE)
        report["stack"]=self.stack()
        self.save(report)
        report["light"]=self.light()
        self.save(report)


if __name__ == "__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("out",type=Path)
    cli.add_argument("--light-only",action="store_true")
    args=cli.parse_args()
    replay=FeedbackReference(args.out,2)
    try:
        replay.run(args.light_only)
    finally:
        replay.close()
