#!/usr/bin/env python3
"""Attach test observers to a staged R11 release site, not to product source."""
import argparse
import hashlib
import json
import shutil
from pathlib import Path


def integer(data, i):
    result, shift = 0, 0
    while True:
        byte = data[i]
        i += 1
        result |= (byte & 0x7f) << shift
        if byte < 0x80:
            return result, i
        shift += 7


def sections(data, start):
    i = start
    while i < len(data):
        kind = data[i]
        n, at = integer(data, i + 1)
        yield kind, data[at:at+n]
        i = at + n
    assert i == len(data)


def get_name(data, i):
    size, at = integer(data, i)
    return data[at:at+size].decode(), at + size


def names_from_wasm(wasm):
    for kind, payload in sections(wasm, 8):
        if kind != 0:
            continue
        name, at = get_name(payload, 0)
        if name != 'name':
            continue
        for kind, data in sections(payload, at):
            if kind == 1:  # Function names use the exact runtime function index.
                n, pos = integer(data, 0)
                for _ in range(n):
                    index, pos = integer(data, pos)
                    name, pos = get_name(data, pos)
                    yield index, name


def sha(data):
    return hashlib.sha256(data).hexdigest()


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument('site', type=Path)
    cli.add_argument('--named-package', type=Path,
                     help='Use an optimized release with function names as a separate attribution run')
    args = cli.parse_args()
    probe_src = Path(__file__).with_name('browser-probe.js')
    site = args.site
    stock = (site/'pkg/op_host_web_bg.wasm').read_bytes()
    if args.named_package:
        assert (site/'build-manifest.json').is_file(), 'expected an R11 staging copy'
        shutil.rmtree(site/'pkg/snippets')
        for leaf in args.named_package.iterdir():
            target = site/'pkg'/leaf.name
            if leaf.is_dir():
                shutil.copytree(leaf, target)
            else:
                shutil.copyfile(leaf, target)
    actor = (site/'pkg/op_host_web_bg.wasm').read_bytes()
    stock_sec = [(kind, sha(data)) for kind, data in sections(stock, 8) if kind]
    actor_sec = [(kind, sha(data)) for kind, data in sections(actor, 8) if kind]
    symbols = {i: s for i, s in names_from_wasm(actor) if
               any(k in s for k in ('op_host_web::', 'wasm_bindgen::', 'core::ops::function'))}
    if args.named_package:
        assert any('repaint_coalescer' in s for s in symbols.values()), 'no coalescer symbol'
    document = site/'index.html'
    html = document.read_text()
    script = '<script type="module" src="/browser-probes.mjs"></script>'
    assert html.count(script) == 1 and '/r15-probe.js' not in html
    document.write_text(html.replace(script, '<script src="/r15-probe.js"></script>\n' + script))
    shutil.copyfile(probe_src, site/'r15-probe.js')
    bridge, = (site/'pkg/snippets').glob('*/src/op_ck_bridge.js')
    source = bridge.read_text()
    old = 'return globalThis.r11?.observeBridge(host) ?? host;'
    if args.named_package:
        needle = 'export async function opCkInit('
        assert source.count(needle) == 1
        source = source.replace(needle, 'async function r15OriginalCkInit(') + '''
export async function opCkInit(...args) {
  const host = await r15OriginalCkInit(...args);
  return globalThis.r11?.observeBridge(host) ?? host;
}
'''
    assert source.count(old) == 1, 'R11 stage required'
    bridge.write_text(source.replace(old, '''
  const observed = globalThis.r11?.observeBridge(host) ?? host;
  return globalThis.r15?.observeBridge(observed) ?? observed;
'''))
    (site/'r15-symbols.json').write_text(json.dumps(symbols, separators=(',', ':')) + '\n')
    binding = {
        'variant': 'release-with-names' if args.named_package else 'stock-release',
        'engineWasmSha256': sha(actor), 'stockWasmSha256': sha(stock),
        'sameExecutableSectionsAsStock': stock_sec == actor_sec,
        'actorNonCustomSections': actor_sec,
        'symbolsSha256': sha((site/'r15-symbols.json').read_bytes()),
        'probeSha256': sha(probe_src.read_bytes()), 'stageBridgeSha256': sha(bridge.read_bytes()),
    }
    (site/'r15-manifest.json').write_text(json.dumps(binding, indent=2) + '\n')


if __name__ == '__main__':
    main()
