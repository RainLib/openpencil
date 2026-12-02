#!/usr/bin/env python3
"""Instrument a fresh, disposable R11 stage, optionally with R15 symbols."""
import argparse
import hashlib
import json
import shutil
import subprocess
import sys
from pathlib import Path


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument('site', type=Path)
    cli.add_argument('--named-package', type=Path)
    cli.add_argument('--gpu', action='store_true', help='Add GL queries in a separate diagnostic run')
    opts = cli.parse_args()
    here = Path(__file__).resolve().parent
    site = opts.site
    cmd = [sys.executable, str(here.parent/'r15-play-frame-owner/stage-probe.py'), str(site)]
    if opts.named_package:
        cmd += ['--named-package', str(opts.named_package)]
    subprocess.run(cmd, check=True)
    html = site/'index.html'
    browser = '<script type="module" src="/browser-probes.mjs"></script>'
    script = '<script src="/r19-probe.js" data-gpu="%s"></script>' % str(opts.gpu).lower()
    original = html.read_text()
    assert original.count(browser) == 1
    html.write_text(original.replace(browser, script+'\n'+browser))
    shutil.copyfile(here/'browser-probe.js', site/'r19-probe.js')
    bridge, = (site/'pkg/snippets').glob('*/src/op_ck_bridge.js')
    old = 'return globalThis.r15?.observeBridge(observed) ?? observed;'
    source = bridge.read_text()
    assert source.count(old) == 1
    bridge.write_text(source.replace(old, '''
  const withOwner = globalThis.r15?.observeBridge(observed) ?? observed;
  return globalThis.r19?.observeBridge(withOwner) ?? withOwner;
'''))
    manifest = {
        'gpuQueryLane': opts.gpu,
        'probeSha256': hashlib.sha256((site/'r19-probe.js').read_bytes()).hexdigest(),
        'bridgeSha256': hashlib.sha256(bridge.read_bytes()).hexdigest(),
        'releaseStage': json.loads((site/'r15-manifest.json').read_text()),
    }
    (site/'r19-manifest.json').write_text(json.dumps(manifest, indent=2)+'\n')


if __name__ == '__main__':
    main()
