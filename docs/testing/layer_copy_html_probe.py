"""Verify only a new write in the owned headless Chrome page."""

import hashlib

from goodies_asset_center_replay import until

PROBE = r"""(() => {
  const clipboard = Clipboard.prototype;
  const address = location.href, origin = location.origin;
  const audit = window.htmlClipboardAudit = {writes:[], input:[]};
  for (const name of ['pointerdown','contextmenu','click','keydown','focusin']) {
    document.addEventListener(name, e => {
      if (e.isTrusted) audit.input.push({name,key:e.key,code:e.code,x:e.clientX,y:e.clientY,
        role:e.target.getAttribute?.('role'), label:e.target.getAttribute?.('aria-label'),
        at:performance.now()});
    }, true);
  }
  for (const method of ['write','writeText']) {
    const original = clipboard[method];
    clipboard[method] = function(value) {
      if (location.href !== address) return Promise.reject(new Error('Not the owned scratch page'));
      const types = method === 'writeText' ? [['text/plain']] : value.map(item=>item.types);
      const row = {method,types,origin,at:performance.now(),status:'pending',
                   trustedActivation:navigator.userActivation.isActive};
      audit.writes.push(row);
      return original.call(this,value).then(result => {
        row.status='written';
        return result;
      }, error => {
        row.status=error.name;
        throw error;
      });
    };
  }
  audit.readOwn = async index => {
    if (location.href!==address || location.origin!==origin ||
        index!==audit.writes.length-1 || audit.writes[index]?.status!=='written') return null;
    const items = await navigator.clipboard.read();
    const result = [];
    for (const item of items) {
      const payload = {};
      for (const type of item.types) {
        if (type==='text/plain' || type==='text/html') payload[type]=await (await item.getType(type)).text();
      }
      result.push({types:item.types,payload});
    }
    return result;
  };
  return true;
})()"""


def own_text(js, out, tag, index):
    writes = until(
        lambda: js("htmlClipboardAudit.writes"),
        lambda rows: len(rows) > index and rows[index]["status"] != "pending",
        "the explicit copy did not resolve a browser clipboard write",
    )
    assert len(writes) == index + 1
    assert writes[index]["status"] == "written" and writes[index]["trustedActivation"], writes[index]
    items = js(f"htmlClipboardAudit.readOwn({index})")
    assert len(items) == 1 and items[0]["payload"], items
    payload = items[0]["payload"]
    result = {**writes[index], "actualMime": items[0]["types"], "payloads": {}}
    for mime, text in payload.items():
        assert text.strip(), mime
        name = f"{tag}-{'plain.txt' if mime == 'text/plain' else 'rich.html'}"
        data = text.encode("utf-8")
        (out / name).write_bytes(data)
        result["payloads"][mime] = {
            "file": name, "bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()
        }
    return result, payload
