#!/usr/bin/env python3
"""Exercise actual Tailwind clipboard output and open unmodified HTML offline."""

import argparse
import json
from pathlib import Path
import subprocess

from editor_menus_replay import NARROW, WIDE
from goodies_asset_center_replay import ROOT
from layer_copy_as_replay import CHILD, HTML, JSON, OPENER, PNG, SVG, TAILWIND, box, center
from layer_copy_html_replay import HtmlReplay, offline_file


class TailwindReplay(HtmlReplay):
    entry_id=TAILWIND
    entry_name="tailwind"

    def steady(self):
        panel=super().steady()
        rows=[panel["ids"][str(i)] for i in (HTML,TAILWIND,JSON,PNG,SVG)]
        assert box(panel,CHILD)[3]==148
        assert [row["name"] for row in rows]==[
            "Copy as HTML + CSS","Copy as HTML + Tailwind","Copy as JSON","Copy as PNG","Copy as SVG",
        ]
        assert all(row["role"]=="menuitem" for row in rows)
        assert [row["box"][1]-rows[0]["box"][1] for row in rows]==[0,28,56,84,112]
        return panel

    def confirmed(self,tag,index,kind):
        receipt,file=super().confirmed(tag,index,kind)
        html=file.read_text()
        assert "op-tailwind-utilities" in html and " class=\"" in html
        assert " style=" not in html and "@import" not in html
        if kind=="frame":
            for utility in (
                "w-[293px]", "top-[52px]", "overflow-hidden", "rounded-[8px]",
                "bg-[rgba(244,162,93,1)]", "text-[16px]", "font-bold", "italic",
            ):
                assert utility in html,utility
        return receipt,file

    def render_copy(self,file,image,env,kind):
        dom=offline_file(file,image,env,kind)
        assert dom["utilityRules"]>3 and dom["inlineStyles"]==0,dom
        classes={name:dom[name]["classes"] for name in ("frame","rect","caption","wrapper") if dom[name]}
        assert all("box-border" in tokens for tokens in classes.values())
        if compiler:=self.args.tailwind_package:
            compiled=file.with_name(file.stem+"-tw-v4.html")
            command=["node", ROOT/"tools/replay-layer-copy-tailwind-compile.mjs",compiler,file,compiled]
            evidence=json.loads(subprocess.check_output(command,text=True))
            rendered=offline_file(compiled,image.with_name(image.stem+"-tw-v4.png"),env,kind)
            assert rendered["inlineStyles"]==0
            # Exact computed results for dimensions, offsets, color, radius,
            # typography, and winding without the built-in offline stylesheet.
            for key in ("frame","rect","caption","wrapper","vector","paintedSample"):
                assert rendered[key]==dom[key],(key,rendered[key],dom[key])
            evidence["file"]=compiled.name
            dom["officialTailwind"]=evidence
        return dom

    def rectangle(self,env):
        self.resize(env)
        row=self.select("Copy HTML rectangle")
        before=self.document()
        root=self.root(row)
        self.move(*center(box(root,OPENER)))
        panel=self.steady()
        self.move(*center(box(panel,TAILWIND)))
        self.focus(TAILWIND)
        self.shot(f"{env['w']}-tailwind-rectangle-hover",env)
        index=self.js("htmlClipboardAudit.writes.length")
        self.click_id(TAILWIND)
        receipt,file=self.confirmed(f"{env['w']}-rectangle-pointer",index,"rectangle")
        self.selected(row)
        assert self.document()==before
        return {"write":receipt, "offline":self.render_copy(file,self.output/f"{env['w']}-offline-rectangle.png",env,"rectangle")}

    def run(self):
        super().run()
        for env in (WIDE,NARROW):
            self.receipts[str(env["w"])]["rectangle"]=self.rectangle(env)
        self.receipts["trustedInput"]=self.js("htmlClipboardAudit.input")
        print("PASS stand-alone rectangle at both widths, five real rows and static Tailwind CSS",flush=True)


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--daemon",type=Path,required=True)
    cli.add_argument("--bundle",type=Path,required=True)
    cli.add_argument("--out",type=Path,required=True)
    cli.add_argument("--tailwind-package",type=Path,help="Optional existing Tailwind v4 package for independent compilation")
    cli.set_defaults(headless=True)
    replay=TailwindReplay(cli.parse_args())
    try:
        replay.run()
    finally:
        replay.close()
