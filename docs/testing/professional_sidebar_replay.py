#!/usr/bin/env python3
"""R134 sidebar geometry and trusted pointer replay with a prebuilt local editor."""

import argparse
import hashlib
import json
from pathlib import Path
from urllib.request import urlopen

from goodies_asset_center_replay import until
from goodies_shader_tiles_replay import LocalChrome, local_daemon
from responsive_inspector_replay import CANVAS, PANE, SIDEBAR, TOOLS, Replay


LAYERS = "1000"
WIDTHS = (820, 768, 767, 640, 600, 562, 548, 443, 442, 441, 440, 128)


def geometry(run, width, mode, sidebar, baseline, tag):
    right = width - 229 if mode == "full" else width
    if not sidebar:
        edge = 0
    elif baseline:
        edge = min(386, right - min(200, right*.5))
    else:
        edge = min(386, max(right-56, 0))
    # Sidebar and its rail share the live transition, not just a boolean.
    run.wait(lambda s: run.has(s, CANVAS, TOOLS)
             and run.box(s, CANVAS)[0::2] == [edge,right], f"settled {tag} geometry")
    s = run.measure(tag, mode, sidebar)
    canvas = run.box(s, CANVAS)
    tools = run.box(s, TOOLS)
    assert [canvas[0], canvas[2]] == [edge, right], (width, mode, canvas)
    assert [tools[0], tools[2]] == [edge+8, edge+44], (width, mode, tools)
    if mode == "full":
        assert run.box(s, PANE)[0::2] == [width-229,width-8]
    if sidebar:
        layers = run.box(s, LAYERS)
        assert layers[0::2] == [8,edge], (width, mode, layers)
        run.receipt[tag]["layer-body"] = layers
    else:
        assert LAYERS not in s["nodes"], s["nodes"].get(LAYERS)
    return s


def exercise(run, baseline):
    blank = run.doc()
    assert not blank["children"]
    run.wait(lambda s: not any(e["role"] == "treeitem" for e in s["nodes"].values()), "blank fixture")
    geometry(run,820,"hidden",True,baseline,"start")
    run.control(SIDEBAR)
    geometry(run,820,"hidden",False,baseline,"draw-on-open-canvas")
    run.b.js("""window.r134Draw=[];
      ['pointerdown','pointerup'].forEach(kind=>document.addEventListener(kind,e=>{
        r134Draw.push([e.type,e.isTrusted,e.clientX,e.clientY]);
      },{capture:true,once:true}));""")
    run.b.call("key","r")
    run.b.call("move",[329,575])
    run.b.call("down")
    run.b.call("move",[519,609])
    run.b.call("up")
    run.b.call("key","v")
    run.receipt["draw"] = run.b.js("r134Draw")
    assert run.receipt["draw"] == [["pointerdown",True,329,575],["pointerup",True,519,609]]
    [rectangle] = until(lambda:run.doc()["children"], bool, "authored Rectangle")
    assert rectangle["type"] == "rectangle" and 190 == rectangle["width"], rectangle
    assert rectangle["height"] == 34, rectangle
    authored = run.doc()
    run.control(SIDEBAR)
    run.wait(lambda s: run.selection(s)==[rectangle["name"]], "selected real Rectangle")
    for width in WIDTHS:
        run.resize_to(width)
        mode = "full" if width >= 768 else "hidden"
        geometry(run,width,mode,True,baseline,f"selected-{width}")
        assert run.doc() == authored
    run.resize_to(562)
    geometry(run,562,"hidden",True,baseline,"selected-return-562")
    sample = (384,590)
    left_covered = run.pixel("selected-return-562",*sample)
    authored_paint = run.pixel("selected-return-562",431,590)
    difference = sum(abs(a-b) for a,b in zip(left_covered,authored_paint))
    run.receipt["paint"] = {"at-384":left_covered,"at-431":authored_paint,"diff":difference}
    assert (difference<9) if baseline else (difference>20), run.receipt["paint"]

    run.hit([540,590])
    run.wait(lambda s:not run.selection(s),"deselection on empty canvas")
    run.receipt["sidebar-body-pointer"] = run.hit(sample)
    if baseline:
        run.wait(lambda s:run.selection(s)==[rectangle["name"]],"old inset lets canvas take x384")
        run.hit([540,590])
        run.wait(lambda s:not run.selection(s),"old inset deselected again")
    # The next accepted click is outside the body and Pen's measured grip.
    geometry(run,562,"hidden",True,baseline,"after-body-press")
    if not baseline:
        assert not run.selection(run.state()), "Sidebar body leaked the press to the shape"
    run.receipt["canvas-pointer"] = run.hit([395,590])
    run.wait(lambda s:run.selection(s)==[rectangle["name"]],"canvas owns x395")
    run.hit([540,590])
    run.wait(lambda s:not run.selection(s),"clear before sidebar fold")
    run.control(SIDEBAR)
    geometry(run,562,"hidden",False,baseline,"closed-562")
    assert sum(abs(a-b) for a,b in zip(run.pixel("closed-562",*sample),authored_paint)) <= 8
    assert run.doc() == authored
    run.control(SIDEBAR)
    geometry(run,562,"hidden",True,baseline,"reopened-562")
    assert run.doc() == authored
    run.b.call("key","Meta+z")
    assert until(run.doc,lambda d:not d["children"],"one Undo for Rectangle")==blank
    run.receipt["undo"] = "empty scratch document"


def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--daemon",type=Path,required=True)
    ap.add_argument("--bundle",type=Path,required=True)
    ap.add_argument("--out",type=Path,required=True)
    ap.add_argument("--baseline",action="store_true",help="Expect the R130 200px minimum")
    args=ap.parse_args()
    args.out=args.out.resolve()
    args.out.mkdir(parents=True,exist_ok=True)
    report={"baseline":args.baseline,"wasm":hashlib.sha256((args.bundle/"op_host_web_bg.wasm").read_bytes()).hexdigest()}
    try:
        with local_daemon(args,blank=True) as url:
            assert int(url.split(":")[-1].strip("/")) not in range(4310,4319)
            with urlopen(url+"pkg/op_host_web_bg.wasm",timeout=10) as response:
                assert hashlib.sha256(response.read()).hexdigest() == report["wasm"]
            b=LocalChrome(args.out,url)
            try:
                run=Replay(b,url,820,False)
                report["steps"]=run.receipt
                exercise(run,args.baseline)
            finally:
                b.close()
    finally:
        (args.out/"receipt.json").write_text(json.dumps(report,indent=2)+"\n")


if __name__=="__main__":
    main()
