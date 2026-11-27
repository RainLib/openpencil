#!/usr/bin/env python3
"""Copy HTML + CSS through CanvasKit, then open the actual payload as a local file."""

import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess

from editor_menus_replay import NARROW, WIDE, ZOOM_TRIGGER
from editor_navigation_replay import all_nodes
from goodies_asset_center_replay import ROOT, preview_pixels, until
from layer_copy_as_replay import CHILD, FLIP, HTML, JSON, OPENER, PARENT, PNG, SVG, TAILWIND
from layer_copy_as_replay import CopyReplay, PROBE as MOTION_PROBE, box, center, is_blue, labeled
from layer_copy_html_probe import PROBE, own_text

FRAME, VECTOR = "Copy HTML frame", "Copy HTML vector"
MARKUP = r"""(() => {
  const node=id=>document.querySelector('[data-op-layer="'+id+'"]');
  const bounds=e=>{const b=e.getBoundingClientRect();return [b.x,b.y,b.width,b.height]};
  const inspect = id => {
    const e=node(id); if (!e) return null;
    const cs=getComputedStyle(e);
    return {bounds:bounds(e),bg:cs.backgroundColor, radius:cs.borderRadius, overflow:cs.overflow,
      classes:[...e.classList],
      shadow:cs.boxShadow, text:e.textContent, font:cs.fontFamily, size:cs.fontSize,
      weight:cs.fontWeight, style:cs.fontStyle,height:cs.lineHeight, tracking:cs.letterSpacing,
      align:cs.textAlign,color:cs.color};
  };
  const path=document.querySelector('svg path');
  return {file:location.href, offline:!navigator.onLine, ids:[...document.querySelectorAll('[data-op-layer]')].map(e=>e.dataset.opLayer),
    frame:inspect('html-frame'), rect:inspect('html-box'), caption:inspect('html-caption'),
    wrapper:inspect('html-vector'), inlineStyles:document.querySelectorAll('body [style]').length,
    utilityRules:document.querySelector('#op-tailwind-utilities')?.sheet?.cssRules.length || 0,
    vector:path&&{rect:bounds(path.ownerSVGElement), d:path.getAttribute('d'), length:path.getTotalLength(),
       fill:getComputedStyle(path).fill,winding:path.getAttribute('fill-rule')},
    resources:document.querySelectorAll('script,link,img,video,iframe').length,
    csp:document.querySelector('meta[http-equiv=Content-Security-Policy]')?.content};
})()"""


def offline_file(path, image, env, kind):
    chrome = subprocess.Popen(
        ["node", ROOT/"tools/replay-editor-menu-browser.mjs", path.resolve().as_uri(), "--local-html"],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1,
    )

    def call(cmd, value=None):
        chrome.stdin.write(json.dumps({"cmd":cmd,"value":value})+"\n")
        chrome.stdin.flush()
        result=json.loads(chrome.stdout.readline())
        assert "error" not in result,result
        return result["result"]

    try:
        assert json.loads(chrome.stdout.readline()) == {"result":True}
        call("resize",env)
        dom=until(lambda:call("eval",MARKUP),lambda value:value["ids"],
                  "the actual clipboard HTML did not render as a local file")
        assert dom["file"]==path.resolve().as_uri() and dom["offline"],dom
        assert dom["resources"]==0 and "default-src 'none'" in dom["csp"]
        call("shot",str(image))
        if kind=="frame":
            assert dom["ids"]==["html-frame","html-box","html-caption"],dom
            frame,rect,text=dom["frame"],dom["rect"],dom["caption"]
            assert frame["bounds"][2:]==[293,230] and frame["overflow"]=="hidden"
            assert frame["bg"]=="rgb(250, 250, 250)" and frame["radius"]=="12px"
            assert [rect["bounds"][i]-frame["bounds"][i] for i in (0,1)]==[38,52]
            assert rect["bounds"][2:]==[220,106] and rect["radius"]=="8px"
            assert rect["bg"]=="rgb(244, 162, 93)" and "2px" in rect["shadow"] and "inset" in rect["shadow"]
            assert text["text"]=="HTML <R28> & local" and "Arial" in text["font"]
            assert [text[k] for k in ("size","weight","style","height","tracking","align","color")]==[
                "16px","700","italic","20px","0.5px","center","rgb(17, 24, 39)"],text
            sample=[round(rect["bounds"][0]+25), round(rect["bounds"][1]+17)]
            assert tuple(preview_pixels(image,(*sample,sample[0]+1,sample[1]+1))[:3])==(244,162,93)
            dom["paintedSample"]={"point":sample,"rgb":[244,162,93]}
        elif kind=="rectangle":
            assert dom["ids"]==["html-box"] and dom["rect"],dom
            rect=dom["rect"]
            assert rect["bounds"][2:]==[220,106] and rect["radius"]=="8px"
            assert rect["bg"]=="rgb(244, 162, 93)" and "2px" in rect["shadow"] and "inset" in rect["shadow"]
            x,y=rect["bounds"][:2]
            sample=[round(x+25),round(y+17)]
            assert tuple(preview_pixels(image,(*sample,sample[0]+1,sample[1]+1))[:3])==(244,162,93)
            dom["paintedSample"]={"point":sample,"rgb":[244,162,93]}
        else:
            assert dom["ids"]==["html-vector"] and dom["vector"],dom
            vector=dom["vector"]
            assert vector["d"].strip().lower().endswith("z") and vector["length"]>200
            assert vector["rect"][2:]==[144,107] and vector["winding"]=="evenodd"
            assert vector["fill"]=="rgb(24, 154, 112)",vector
            x,y=vector["rect"][:2]
            sample=[round(x+63),round(y+56)]
            assert tuple(preview_pixels(image,(*sample,sample[0]+1,sample[1]+1))[:3])==(24,154,112)
            dom["paintedSample"]={"point":sample,"rgb":[24,154,112]}
        requests=call("requests")
        assert requests and all(value==dom["file"] for value in requests),requests
        dom["requests"]=requests
        return dom
    finally:
        chrome.stdin.close()
        chrome.wait(timeout=10)


def painted_signature(path, env):
    roi=(435,61,env["w"]-220,env["h"]-42)
    pixels=preview_pixels(path,roi)
    bpp=len(pixels)//((roi[2]-roi[0])*(roi[3]-roi[1]))
    assert bpp in [3,4]
    mask=bytes(pixels[i:i+3]==bytes((244,162,93)) for i in range(0,len(pixels),bpp))
    assert mask.count(1)>250,"sample must contain the actual orange rectangle"
    return {"pixels":mask.count(1),"maskSha256":hashlib.sha256(mask).hexdigest()}


class HtmlReplay(CopyReplay):
    entry_id=HTML
    entry_name="html"

    def prepare(self):
        fixture=self.output/"clipboard-scratch.op"
        shutil.copyfile(ROOT/"docs/testing/fixtures/layer-copy-html.op",fixture)
        self.launch("r28",fixture)
        self.js("(localStorage.setItem('openpencil-rust-web-settings::anon','{\"version\":1,\"locale\":\"en-US\"}'),true)")
        self.input("goto","--url",self.url)
        until(self.ui,lambda u:labeled(u,"treeitem",FRAME),"second-page selection fixture missing")
        self.browser("clipboard-read-permission")
        assert self.js(MOTION_PROBE) and self.js(PROBE)

    def row_named(self, name):
        return labeled(self.ui(),"treeitem",name)

    def select(self, name):
        row=self.row_named(name)
        assert row,name
        self.click_id(row)
        self.selected(row)
        return row

    def selected(self,row):
        return until(self.ui,lambda u:u["ids"][row]["selected"]=="true","actual selection changed")

    def navigate(self,row):
        self.root(row)
        self.key("ArrowDown")
        self.key("ArrowDown")
        self.focus(OPENER)
        self.key("ArrowRight")
        self.focus(HTML)
        if self.entry_id != HTML:
            self.key("ArrowDown")
        return self.focus(self.entry_id)

    def steady(self):
        extra=lambda u:28*sum(bool(box(u,id)) for id in (JSON,TAILWIND))
        panel=until(self.ui,lambda u:box(u,CHILD) and box(u,CHILD)[3]==92+extra(u),
                    "real HTML/PNG/SVG rows did not settle")
        html,png,svg=[box(panel,id) for id in (HTML,PNG,SVG)]
        assert html[1]+28+extra(panel)==png[1] and png[1]+28==svg[1]
        assert panel["ids"][str(HTML)]["role"]=="menuitem"
        return panel

    def render_copy(self,file,image,env,kind):
        return offline_file(file,image,env,kind)

    def confirmed(self, tag, index, kind):
        receipt,typed=own_text(self.js,self.output,tag,index)
        assert receipt["origin"]==self.url.rstrip("/") and receipt["actualMime"]==["text/plain"]
        content=typed["text/plain"]
        assert content.startswith("<!DOCTYPE html>") and "default-src 'none'" in content
        assert not any(value in content for value in ("off-page","not-html-supported","hidden-layer","<link","<script","src="))
        if kind=="frame":
            assert "html-frame" in content and "html-vector" not in content
            assert "HTML &lt;R28&gt; &amp; local" in content and "background-color:" in content
        elif kind=="rectangle":
            assert "html-box" in content and not any(x in content for x in ("html-frame","html-caption","html-vector"))
        else:
            assert "html-vector" in content and "<path" in content and "html-frame" not in content
        file=self.output/f"{tag}.html"
        file.write_bytes(content.encode())
        self.gone(PARENT)
        return receipt,file

    def scenario(self,env):
        w=env["w"]
        self.resize(env)
        row=self.select(FRAME)
        eye=labeled(self.ui(),"button",FRAME+" · Toggle Visibility")
        assert eye
        base=self.document()
        old_x=next(n["x"] for n in all_nodes(base) if n["id"]=="html-frame")
        self.key("ArrowRight")
        edited=until(self.document,lambda d:any(n["id"]=="html-frame" and n["x"]>old_x for n in all_nodes(d)),
                     "real pre-copy nudge")
        before=self.shot(f"{w}-editor-before",env)
        zoom=self.ui()["ids"][str(ZOOM_TRIGGER)]["name"]
        root=self.root(row)
        opening=self.record("pointermove",lambda:self.move(*center(box(root,OPENER))))
        panel=self.steady()
        px,_,pw,_=box(root,PARENT)
        cx,_,cw,_=box(panel,CHILD)
        assert abs(cx-(px+pw+4))<.025 and abs(cw-160.445)<.025
        assert any(f["child"] and f["child"][2]<cw-.15 for f in opening["frames"])
        self.move(*center(box(panel,self.entry_id)))
        self.focus(self.entry_id)
        hover=self.shot(f"{w}-{self.entry_name}-hover",env)
        assert is_blue(hover,box(panel,self.entry_id))
        escaped=self.record("keydown",lambda:self.key("Escape"))
        self.gone(CHILD)
        self.focus(OPENER)
        assert any(f["child"] and f["child"][2]<cw-.15 for f in escaped["frames"])
        self.key("Escape")
        self.gone(PARENT)
        self.focus(eye)
        baseline=self.js("htmlClipboardAudit.writes.length")

        actions={}
        for mode in ("pointer","enter","space","semantic"):
            if mode=="pointer":
                root=self.root(row)
                self.move(*center(box(root,OPENER)))
                self.steady()
                self.click_id(self.entry_id)
            elif mode=="semantic":
                self.root(row)
                self.click_id(OPENER)
                self.steady()
                self.js(f"(document.querySelector('[data-op-a11y-id=\"{self.entry_id}\"]').click(),true)")
            else:
                self.navigate(row)
                self.key("Enter" if mode=="enter" else " ")
            receipt,file=self.confirmed(f"{w}-{mode}",baseline+len(actions),"frame")
            self.focus(eye)
            self.selected(row)
            assert self.document()==edited
            actions[mode]=receipt
            if mode=="pointer":
                local=self.render_copy(file,self.output/f"{w}-offline-frame.png",env,"frame")
        assert len({x["payloads"]["text/plain"]["sha256"] for x in actions.values()})==1
        after=self.shot(f"{w}-editor-after",env)
        assert painted_signature(before,env)==painted_signature(after,env)
        assert self.ui()["ids"][str(ZOOM_TRIGGER)]["name"]==zoom
        self.key("Meta+z")
        until(self.document,lambda doc:doc==base,"one undo must restore only the pre-copy nudge")
        self.receipts[str(w)]={"viewport":env,"open":opening,"childEscape":escaped,
            "rows":{str(id):box(panel,id) for id in (PARENT,CHILD,HTML,TAILWIND,JSON,PNG,SVG)},
            "focusAfter":eye,"oneUndo":True,"zoom":zoom,"writes":actions,"offline":local}

    def vector_and_guards(self):
        self.resize(WIDE)
        row=self.select(VECTOR)
        self.navigate(row)
        index=self.js("htmlClipboardAudit.writes.length")
        self.key("Enter")
        receipt,file=self.confirmed("1298-vector",index,"vector")
        result=self.render_copy(file,self.output/"1298-offline-vector.png",WIDE,"vector")
        self.receipts["vector"]={"write":receipt,"offline":result}
        row=self.select("Other shapes")
        root=self.root(row)
        self.move(*center(box(root,OPENER)))
        unsupported=until(self.ui,lambda u:box(u,PNG) and box(u,SVG),"PNG/SVG fallbacks missing")
        assert not box(unsupported,HTML) and not box(unsupported,TAILWIND) and box(unsupported,JSON)
        before=self.js("htmlClipboardAudit.writes.length")
        self.key("Escape")
        self.gone(CHILD)
        self.key("Escape")
        self.gone(PARENT)
        self.key("Meta+Shift+C")
        assert self.js("htmlClipboardAudit.writes.length")==before
        self.receipts["guard"]={"unsupportedHasJsonPngSvg":True,"noGlobalChord":True}
        self.click(905,720)
        self.resize(FLIP)
        frame=self.row_named(FRAME)
        root=self.root(frame)
        self.move(*center(box(root,OPENER)))
        panel=self.steady()
        x,y,w,h=box(panel,CHILD)
        assert x>=8 and x+w+3.9<=box(panel,PARENT)[0]
        self.shot("520-flipped",FLIP)
        self.receipts["flip"]={"environment":FLIP,"child":[x,y,w,h],"parent":box(panel,PARENT)}
        self.key("Escape")
        self.gone(CHILD)
        self.key("Escape")
        self.gone(PARENT)

    def run(self):
        self.prepare()
        for env in (WIDE,NARROW):
            self.scenario(env)
            print(f"PASS {env['w']}×{env['h']} DPR2 clipboard MIME, keys, CSS, offline, camera and Undo",flush=True)
        self.vector_and_guards()
        self.receipts["trustedInput"]=self.js("htmlClipboardAudit.input")
        print("PASS closed SVG path, network-free local render, unsupported shape and left flip",flush=True)


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--daemon",type=Path,required=True)
    cli.add_argument("--bundle",type=Path,required=True)
    cli.add_argument("--out",type=Path,required=True)
    cli.set_defaults(headless=True)
    replay=HtmlReplay(cli.parse_args())
    try:
        replay.run()
    finally:
        replay.close()
