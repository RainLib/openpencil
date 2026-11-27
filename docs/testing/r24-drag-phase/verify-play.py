#!/usr/bin/env python3
"""Apply the existing R15 single-owner and clock checks to one current run."""
from importlib.util import module_from_spec, spec_from_file_location
import json
from pathlib import Path
import sys


def main():
    root = Path(sys.argv[1])
    target = Path(__file__).resolve().parent.parent/'r15-play-frame-owner'/'compare.py'
    spec = spec_from_file_location('r15_compare', target)
    r15 = module_from_spec(spec)
    spec.loader.exec_module(r15)
    gate = r15.read(root/'passed.json')
    assert gate['repeats'] == 3 and gate['onlyPlay']
    report = []
    for rep in range(1, 4):
        for label in r15.PHASES:
            result, duplicates = r15.row(root, rep, label, None)
            proof = r15.read(root/f'trial-{rep}'/(label+'.json'))
            tail = (proof.get('tail') or {}).get('submits', [])
            frames = proof['trace']['submits'] + tail
            if label in ('a-replay', 'a-to-b', 'b-settled', 'b-to-a'):
                assert not duplicates and result['outsideRaf'] == 0
                assert all(f['raf'] for f in frames), (rep, label)
                assert len({f['raf']['time'] for f in frames}) == len(frames), (rep, label, 'bridge submitted twice in a browser tick')
            if label == 'closed-idle':
                assert not frames, (rep, label)
            report.append({**result, 'tailSubmissions': len(tail)})
    print(json.dumps(report, indent=2))


if __name__ == '__main__':
    main()
