#!/usr/bin/env python3
"""Verify both already-fixed R15 builds, where neither should submit twice."""
import importlib.util
import json
import sys
from pathlib import Path


def main():
    baseline, candidate = map(Path, sys.argv[1:])
    path = Path(__file__).resolve().parent.parent / 'r15-play-frame-owner' / 'compare.py'
    spec = importlib.util.spec_from_file_location('r15_compare', path)
    r15 = importlib.util.module_from_spec(spec)
    sys.dont_write_bytecode = True
    spec.loader.exec_module(r15)
    left = r15.read(baseline / 'environment.json')
    right = r15.read(candidate / 'environment.json')
    assert left['hashes'] == right['hashes']
    for field in ('viewport', 'backing', 'canvasKitGpu', 'glVersion'):
        assert left['page'][field] == right['page'][field]
    payload = {}
    for folder, name in ((baseline, 'baseline'), (candidate, 'candidate')):
        cards = []
        for trial in range(1, 4):
            for phase in r15.PHASES:
                card, duplicates = r15.row(folder, trial, phase, {})
                if phase == 'closed-idle':
                    assert card['submits'] == 0
                elif phase != 'exit-preview':
                    assert not duplicates and card['outsideRaf'] == 0
                cards.append(card)
        payload[name] = cards
    for a, b in zip(payload['baseline'], payload['candidate']):
        assert (a['rep'], a['phase']) == (b['rep'], b['phase'])
        if a['phase'] in ('a-replay', 'b-settled', 'b-to-a'):
            assert a['pixels'] == b['pixels'], (a['phase'], a['pixels'], b['pixels'])
    groups = []
    for name, rows in payload.items():
        groups.append('  '+json.dumps(name)+': [\n'+
                      ',\n'.join('    '+json.dumps(row) for row in rows)+'\n  ]')
    print('{\n'+',\n'.join(groups)+'\n}')


if __name__ == '__main__':
    main()
