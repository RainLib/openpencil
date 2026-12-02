#!/usr/bin/env python3
"""Recheck the unchanged R15 Play path using the recorded release frames."""
import importlib.util
import json
import sys
from pathlib import Path


def main():
    (folder,) = map(Path, sys.argv[1:])
    source = Path(__file__).resolve().parent.parent / 'r15-play-frame-owner' / 'compare.py'
    spec = importlib.util.spec_from_file_location('r15_compare', source)
    r15 = importlib.util.module_from_spec(spec)
    sys.dont_write_bytecode = True
    spec.loader.exec_module(r15)
    assert r15.read(folder / 'passed.json')['repeats'] == 3
    output = []
    for trial in range(1, 4):
        for phase in r15.PHASES:
            record, duplicates = r15.row(folder, trial, phase, {})
            assert not duplicates
            if phase == 'closed-idle':
                assert record['submits'] == 0
            elif phase != 'exit-preview':
                assert record['outsideRaf'] == 0
            output.append(record)
    print('[\n'+',\n'.join('  '+json.dumps(row) for row in output)+'\n]')


if __name__ == '__main__':
    main()
