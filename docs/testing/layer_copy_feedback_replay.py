#!/usr/bin/env python3
"""Measure mounted CanvasKit feedback against real, isolated clipboard writes."""

import argparse
from pathlib import Path
import time

from editor_menus_replay import NARROW, WIDE, ZOOM_TRIGGER
from goodies_asset_center_replay import preview_pixels, until
from layer_copy_as_replay import CHILD, HTML, JSON, OPENER, PARENT, PNG, SVG, TAILWIND, box, center, labeled
from layer_copy_html_probe import own_text
from layer_copy_html_replay import FRAME, HtmlReplay, painted_signature
from png_clipboard_probe import PROBE as PNG_PROBE, own_png

FORMAT_IDS = (HTML,TAILWIND,JSON,PNG,SVG)
FORMATS = ("HTML","Tailwind","JSON","PNG","SVG")
PROBE = r"""(() => {
  const a=window.copyFeedbackAudit={writes:[],mode:null,log:null};
  const root=location.href;
  const node=id=>document.querySelector(`[data-op-a11y-id="${id}"]`);
  const rect=e=>e?.dataset.opBounds?.split(',').map(Number) || null;
  const cards=()=>[...document.querySelectorAll('[role=status]')]
    .map(e=>({id:e.dataset.opA11yId,text:e.ariaLabel,rect:rect(e)}))
    .filter(n=>n.text?.startsWith('Copied as ')).sort((x,y)=>Number(y.id)-Number(x.id));
  a.sample=()=>({at:performance.now(),cards:cards(),focus:document.activeElement?.dataset.opA11yId,
                  parent:rect(node(71003)),child:rect(node(71270))});
  a.arm=(type)=>{
    const log=a.log={before:a.sample(),frames:[],done:false};
    const begin=e=>{
      if (!e.isTrusted) return;
      document.removeEventListener(type,begin,true);
      log.start=performance.now();
      let visible=false;
      const frame=()=>{
        const s=a.sample(); log.frames.push(s);
        visible ||= s.cards.length>0;
        if (s.at-log.start<6400 && (!visible || s.cards.length)) requestAnimationFrame(frame);
        else log.done=true;
      };
      requestAnimationFrame(frame);
    };
    document.addEventListener(type,begin,true);
  };
  for(const name of ['writeText','write']){
    const base=Clipboard.prototype[name];
    Clipboard.prototype[name]=function(value){
      if(location.href!==root) throw Error('Not the owned loopback editor');
      const mode=a.mode; a.mode=null;
      const write={name,start:performance.now(),trusted:navigator.userActivation.isActive,status:'pending'};
      a.writes.push(write);
      const real = mode==='deny'
        ? Promise.reject(new DOMException('Synthetic permission rejection','NotAllowedError'))
        : base.call(this,value);
      return real.then(result=>{
        if(mode!=='hold') return result;
        return new Promise(resolve=>{
          write.stagedAt=performance.now();
          a.release=()=>{a.release=null;resolve(result);};
        });
      }).then(result=>{
        write.status='written';write.done=performance.now();return result;
      },reason=>{
        write.status=reason.name;write.done=performance.now();throw reason;
      });
    };
  }
  const fetch=window.fetch;
  a.rejectRasterOnce=false;
  window.fetch=function(input,...rest){
    if(a.rejectRasterOnce && new URL(input.url??input,root).origin===location.origin &&
       new URL(input.url??input,root).pathname==='/api/export/raster'){
      a.rejectRasterOnce=false;
      return Promise.resolve(new Response('R36 synthetic local exporter failure',{status:503}));
    }
    return fetch.call(window,input,...rest);
  };
  return true;
})()"""


class FeedbackReplay(HtmlReplay):
    def sample(self):
        return self.js("copyFeedbackAudit.sample()")

    def open_format(self,row,ident,mode):
        root=self.root(row)
        if mode=="pointer":
            self.move(*center(box(root,OPENER)))
            self.steady()
            self.move(*center(box(self.ui(),ident)))
        else:
            self.key("ArrowDown")
            self.key("ArrowDown")
            self.focus(OPENER)
            self.key("ArrowRight")
            self.focus(HTML)
            for _ in range(FORMAT_IDS.index(ident)):
                self.key("ArrowDown")
        self.focus(ident)

    def activate(self,ident,mode):
        if mode=="pointer":
            self.click_id(ident)
        else:
            self.key("Enter")

    def written(self,tag,ident,cursor):
        if ident==PNG:
            return own_png(self.js,self.output/f"{tag}.png",cursor)
        receipt,value=own_text(self.js,self.output,tag,cursor)
        assert receipt["actualMime"]==["text/plain"] and value["text/plain"].strip()
        return receipt

    def current_card(self):
        sample=self.sample()
        return sample["cards"][0] if sample["cards"] else None

    def measure(self,env,row,eye,index,mode):
        ident,name=FORMAT_IDS[index],FORMATS[index]
        label="Copied as "+name
        tag=f"{env['w']}-{name.lower()}"
        scope="pngClipboardAudit" if ident==PNG else "htmlClipboardAudit"
        assert not self.sample()["cards"]
        self.open_format(row,ident,mode)
        self.shot(tag+"-menu",env)
        cursor=self.js(f"{scope}.writes.length")
        ledger=self.js("copyFeedbackAudit.writes.length")
        event="pointerdown" if mode=="pointer" else "keydown"
        self.js(f"(copyFeedbackAudit.arm('{event}'),true)")
        self.activate(ident,mode)
        ack=until(lambda:self.js(f"copyFeedbackAudit.writes[{ledger}]"),
                  lambda r:r and r["status"]=="written","write did not acknowledge")
        assert ack["trusted"]
        initial=until(self.current_card,lambda c:c and c["rect"],"no painted receipt after a real copy")
        assert initial["text"]==label,initial
        if index in (0,3):
            self.shot(tag+"-enter",env)
        receipt=self.written(tag,ident,cursor)
        settled=until(self.current_card,lambda c:c and c["rect"][1]==52.0,"copy receipt never settled")
        self.focus(eye)
        self.gone(PARENT)
        self.gone(CHILD)
        self.selected(row)
        x,y,r,b=settled["rect"]
        canvas_span=(705,1061) if env["w"]==1298 else (394,583)
        assert (x,r)==canvas_span and (y,b-y)==(52.0,53.5),settled
        shot=self.shot(tag+"-shown",env)
        pixel=(round(r-12),round(y+18))
        assert tuple(preview_pixels(shot,(*pixel,pixel[0]+1,pixel[1]+1))[:3])==(39,39,42)
        leaving=until(self.sample,lambda s:s["at"]-ack["done"]>3700 and s["cards"]
                      and s["cards"][0]["rect"][1]<51.9,"copy receipt did not animate out",7)
        if index in (0,3):
            self.shot(tag+"-exit",env)
        log=until(lambda:self.js("copyFeedbackAudit.log.done ? copyFeedbackAudit.log : null"),
                  bool,"copy receipt remained without input",7)
        assert not log["frames"][-1]["cards"],log["frames"][-1]
        samples=[s for s in log["frames"] if s["cards"]]
        assert all(s["at"]>=ack["done"]-1 for s in samples)
        assert any(s["cards"][0]["rect"][1]<51 for s in samples if s["at"]-ack["done"]<400)
        assert 3950<leaving["at"]-ack["done"]<4290, leaving["at"]-ack["done"]
        assert 4150<log["frames"][-1]["at"]-ack["done"]<4600
        return {"clipboard":receipt,"write":ack,"initial":initial,"settled":settled,
                "exit":leaving,"focus":eye,"trace":log}

    def at_width(self,env):
        self.resize(env)
        row=self.select(FRAME)
        eye=labeled(self.ui(),"button",FRAME+" · Toggle Visibility")
        assert eye
        doc=self.document()
        self.key("ArrowRight")
        changed=until(self.document,lambda d:d!=doc,"prior edit must land before the copy checks")
        initial=self.shot(f"{env['w']}-before",env)
        zoom=self.ui()["ids"][str(ZOOM_TRIGGER)]["name"]
        receipts={}
        for index,name in enumerate(FORMATS):
            mode="pointer" if (index+(env["w"]==820))%2==0 else "keyboard"
            receipts[name]=self.measure(env,row,eye,index,mode)
            assert self.document()==changed
            print(f"PASS {env['w']} {name} {mode}",flush=True)
        after=self.shot(f"{env['w']}-after",env)
        assert painted_signature(initial,env)==painted_signature(after,env)
        assert zoom==self.ui()["ids"][str(ZOOM_TRIGGER)]["name"]
        self.key("Meta+z")
        until(self.document,lambda d:d==doc,"one Undo must restore only the earlier edit")
        self.receipts[str(env["w"])]={"env":env,"formats":receipts,"oneUndo":True,"zoom":zoom}

    def rejected(self,row,ident):
        if ident==PNG:
            self.js("(copyFeedbackAudit.rejectRasterOnce=true,true)")
        else:
            self.js("(copyFeedbackAudit.mode='deny',true)")
        self.open_format(row,ident,"keyboard")
        ix=self.js("copyFeedbackAudit.writes.length")
        self.activate(ident,"keyboard")
        err=until(lambda:self.js(f"copyFeedbackAudit.writes[{ix}]"),
                  lambda s:s and s["status"]!="pending","rejected write did not resolve")
        assert err["status"]!="written"
        self.gone(PARENT)
        time.sleep(.2)
        assert not self.sample()["cards"],err
        return err

    def guards(self):
        self.resize(WIDE)
        row=self.select(FRAME)
        notes={"deniedText":self.rejected(row,JSON),"failedRaster":self.rejected(row,PNG)}
        self.open_format(row,SVG,"keyboard")
        index=self.js("copyFeedbackAudit.writes.length")
        self.key("Escape")
        self.gone(CHILD)
        self.focus(OPENER)
        self.key("Escape")
        self.gone(PARENT)
        assert self.js("copyFeedbackAudit.writes.length")==index and not self.sample()["cards"]
        self.open_format(row,HTML,"pointer")
        cursor=self.js("htmlClipboardAudit.writes.length")
        self.js("(copyFeedbackAudit.mode='hold',true)")
        self.activate(HTML,"pointer")
        held=until(lambda:self.js(f"copyFeedbackAudit.writes[{index}]"),
                   lambda w:w and "stagedAt" in w,"held acknowledgement not staged")
        self.gone(PARENT)
        time.sleep(.19)
        assert not self.sample()["cards"] and held["status"]=="pending"
        self.js("(copyFeedbackAudit.release(),true)")
        until(self.current_card,lambda c:c and c["text"]=="Copied as HTML","released acknowledgement not painted")
        notes["delayedRealWrite"]=self.written("acknowledged-later",HTML,cursor)
        self.open_format(row,JSON,"keyboard")
        self.activate(JSON,"keyboard")
        notes["stackCopy"]=self.written("stack-json",JSON,cursor+1)
        stack=until(self.sample,lambda s:len(s["cards"])==2 and all(c["rect"] for c in s["cards"])
                         and abs(s["cards"][1]["rect"][1]-67.3375)<.1,"two real notices should stack")
        self.shot("stack-collapsed",WIDE)
        x,y,r,b=stack["cards"][0]["rect"]
        self.move((x+r)/2,(y+b)/2)
        expanded=until(self.sample,lambda s:len(s["cards"])==2 and abs(s["cards"][1]["rect"][1]-119.5)<.1,
                       "hover did not expand the measured gap")
        self.shot("stack-hover",WIDE)
        time.sleep(4.1)
        assert len(self.sample()["cards"])==2
        self.move(660,350)
        until(self.sample,lambda s:not s["cards"],"hover paused the timer permanently",8)
        self.receipts["guards"]={**notes,"nestedEscapeNoWrite":True,"stack":stack,"expanded":expanded,"hoverPaused":True}

    def light(self):
        self.resize(WIDE)
        row=self.select(FRAME)
        button=labeled(self.ui(),"button","Light mode")
        if button:
            self.click_id(button)
        else:
            # The editor toolbar does not mirror all its view buttons.
            self.click(1230,26)
        self.open_format(row,JSON,"keyboard")
        index=self.js("htmlClipboardAudit.writes.length")
        self.activate(JSON,"keyboard")
        receipt=self.written("light-1298-json",JSON,index)
        live=until(self.current_card,lambda c:c and c["rect"][1]==52.0,"light receipt did not settle")
        shot=self.shot("light-1298-json-shown",WIDE)
        x,y,r,b=live["rect"]
        at=(round(r-12),round(y+18))
        assert tuple(preview_pixels(shot,(*at,at[0]+1,at[1]+1))[:3])==(255,255,255)
        self.receipts["light"]={"card":live,"clipboard":receipt}

    def run(self):
        self.prepare()
        assert self.js(PNG_PROBE) and self.js(PROBE)
        for env in (WIDE,NARROW):
            self.at_width(env)
        self.guards()
        self.light()


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--daemon",type=Path,required=True)
    cli.add_argument("--bundle",type=Path,required=True)
    cli.add_argument("--out",type=Path,required=True)
    cli.set_defaults(headless=True)
    replay=FeedbackReplay(cli.parse_args())
    try:
        replay.run()
    finally:
        replay.close()
