#!/usr/bin/env python3
"""Attach R19 listeners to a disposable R11 site, without per-frame stacks."""
import argparse
import hashlib
import json
import subprocess
import sys
from pathlib import Path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('site', type=Path)
    parser.add_argument('lane', choices=['phase', 'gpu'])
    opts = parser.parse_args()
    stage = Path(__file__).resolve().parent.parent/'r19-glass-drag'/'stage-probe.py'
    subprocess.run([sys.executable, str(stage), str(opts.site)] +
                   (['--gpu'] if opts.lane == 'gpu' else []), check=True)
    probe = opts.site/'r19-probe.js'
    old = probe.read_text()
    needle = "window.r19.begin(label, { stack: !wantsGpu });"
    assert old.count(needle) == 1
    probe.write_text(old.replace(needle, 'window.r19.begin(label, { stack: false });'))
    out = {'lane': opts.lane, 'stacks': False,
           'probeSha256': hashlib.sha256(probe.read_bytes()).hexdigest(),
           'r19': json.loads((opts.site/'r19-manifest.json').read_text())}
    (opts.site/'r24-manifest.json').write_text(json.dumps(out, indent=2)+'\n')


if __name__ == '__main__':
    main()
