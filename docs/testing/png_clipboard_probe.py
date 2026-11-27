"""Read only a write made by the current scratch origin in headless Chromium."""

import json
import struct

from goodies_asset_center_replay import preview_pixels, until

MIME = "image/png"
PROBE = r"""(() => {
  const write = Clipboard.prototype.write;
  const scratch = location.href;
  const probe = window.pngClipboardAudit = { writes:[], input:[] };
  for (const event of ['click','contextmenu','keydown','pointerdown']) {
    document.addEventListener(event, e=>{
      if (e.isTrusted) probe.input.push({event, key:e.key, shift:e.shiftKey, meta:e.metaKey,
        x:e.clientX, y:e.clientY, target:e.target.getAttribute?.('aria-label'), at:performance.now()});
    },true);
  }
  Clipboard.prototype.write = function(items) {
    if (location.href !== scratch) return Promise.reject(new Error('Wrong scratch page'));
    const result = {types:items.map(item=>item.types),status:'pending',origin:location.origin,
      trustedActivation:navigator.userActivation.isActive, at:performance.now()};
    probe.writes.push(result);
    return write.call(this,items).then(value=>{
      result.status='written'; return value;
    },error=>{
      result.status=error.name; throw error;
    });
  };
  probe.readOwn = async index => {
    const row = probe.writes[index];
    if (!row || row.origin!==location.origin || location.href!==scratch || row.status!=='written'
        || index!==probe.writes.length-1 || !row.types.flat().includes('image/png')) return null;
    const items = await navigator.clipboard.read();
    const target = items.find(item=>item.types.includes('image/png'));
    const blob = await target.getType('image/png');
    return {mime:blob.type,types:target.types,bytes:[...new Uint8Array(await blob.arrayBuffer())]};
  };
  return true;
})()"""


def extent(path):
    data = path.read_bytes()
    assert data[:16] == b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR", path
    return struct.unpack_from(">II", data, 16)


def pixel(path, x, y):
    return list(preview_pixels(path, (x,y,x+1,y+1)))


def own_png(js, output, index):
    writes = until(lambda: js("pngClipboardAudit.writes"),
                   lambda rows: len(rows)>index and rows[index]["status"]!="pending",
                   "the explicit scratch action did not resolve a browser clipboard write", 8)
    assert writes[index]["status"]=="written" and writes[index]["trustedActivation"], writes[index]
    got = js(f"pngClipboardAudit.readOwn({index})")
    assert got and got["mime"]==MIME and got["types"]==[MIME], got and got["types"]
    output.write_bytes(bytes(got["bytes"]))
    w,h = extent(output)
    return {**writes[index],"dimensions":[w,h],"bytes":len(got["bytes"]),
            "corner":pixel(output, 0, 0),"center":pixel(output, w//2, h//2)}


def write_report(output, name, report):
    (output/name).write_text(json.dumps(report, ensure_ascii=False, indent=2)+"\n")
