#!/usr/bin/env python3
"""Instrument only the staged wasm-bindgen snippet, never the product source."""
import hashlib
import json
import shutil
import subprocess
import sys
from pathlib import Path

site = Path(sys.argv[1])
manifest = json.loads((site / 'workload.json').read_text())
hashes = {}
for key, scene in manifest['scenes'].items():
    dst = site / 'fixtures' / f'{key}.op'
    shutil.copyfile(scene['source'], dst)
    hashes[key] = hashlib.sha256(dst.read_bytes()).hexdigest()
(site / 'fixture-hashes.json').write_text(json.dumps(hashes, indent=2) + '\n')

bridge, = (site / 'pkg' / 'snippets').glob('*/src/op_ck_bridge.js')
original = bridge.read_text()
declaration = 'export async function opCkInit('
assert original.count(declaration) == 1
marker = 'const host = await r11OriginalCkInit(...args);'
assert marker not in original
instrumented = original.replace(declaration, 'async function r11OriginalCkInit(') + '''
export async function opCkInit(...args) {
  const host = await r11OriginalCkInit(...args);
  return globalThis.r11?.observeBridge(host) ?? host;
}
'''
bridge.write_text(instrumented)
sha = lambda contents: hashlib.sha256(contents).hexdigest()
build = {
    'git': subprocess.check_output(['git', 'rev-parse', 'HEAD'], text=True).strip(),
    'profile': 'release',
    'wasm_sha256': sha((site / 'pkg' / 'op_host_web_bg.wasm').read_bytes()),
    'canvaskit_sha256': sha((site / 'canvaskit' / 'canvaskit.wasm').read_bytes()),
    'bridge_original_sha256': sha(original.encode()),
    'bridge_observed_sha256': sha(instrumented.encode()),
}
(site / 'build-manifest.json').write_text(json.dumps(build, indent=2) + '\n')
