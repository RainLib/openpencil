#!/usr/bin/env python3
"""Recompute and validate R15 from the original CDP traces."""
import argparse
import csv
import hashlib
import json
import statistics
from collections import Counter, defaultdict
from pathlib import Path


PHASES = ('a-replay', 'a-to-b', 'b-settled', 'b-to-a', 'exit-preview', 'closed-idle')


def read(path):
    return json.loads(path.read_text())


def clock_ms(frame):
    return {c['screen']: round(c['time'] * 1000) for c in frame['shader']}


def transition(label, frames):
    if label not in ('a-to-b', 'b-to-a'):
        return {}
    old, new = ('A', 'B') if label == 'a-to-b' else ('B', 'A')
    dual = [i for i, f in enumerate(frames) if len(clock_ms(f)) == 2]
    assert dual, label
    incoming = [clock_ms(frames[i])[new] for i in dual]
    frozen = {clock_ms(frames[i])[old] for i in dual}
    assert len(frozen) == 1, (label, frozen)
    assert incoming[0] < 60 and 755 <= incoming[-1] < 800, (label, incoming)
    assert all(a <= b for a, b in zip(incoming, incoming[1:])), (label, incoming)
    terminal = next((i for i in range(dual[-1]+1, len(frames)) if
                     set(clock_ms(frames[i])) == {new}), None)
    assert terminal is not None, (label, 'terminal frame missing')
    assert 799 <= clock_ms(frames[terminal])[new] <= 850, (label, clock_ms(frames[terminal]))
    return dict(incomingFirstMs=incoming[0], incomingLastDualMs=incoming[-1], frozenOutgoingMs=frozen.pop(),
                incomingFirstSoloMs=clock_ms(frames[terminal])[new],
                firstSoloAfterFirstDualMs=round(frames[terminal]['end']-frames[dual[0]]['end'], 3))


def attest_stack(trace, frames, symbols):
    def path(i):
        return [[symbols[str(n)], pc] for n, pc in trace['stacks'][i] if str(n) in symbols] if i is not None else []

    for frame in frames:
        submit = path(frame['stack'])
        schedule = path(frame['raf'].get('from') if frame['raf'] else None)
        assert frame['path'] == submit and frame['scheduledPath'] == schedule
        names = [n for n, _ in submit]
        owner = ('direct-preview-pump' if any('preview_pump::' in n for n in names)
                 else 'repaint-coalescer' if any('repaint_coalescer::schedule_frame' in n for n in names)
                 else 'other-raf' if frame['raf'] else 'outside-raf')
        assert frame['owner'] == owner


def row(root, rep, label, symbols):
    proof = read(root/f'trial-{rep}'/(label+'.json'))
    t = proof['trace']
    fs = t['submits']
    groups = defaultdict(list)
    for f in fs:
        if f['raf']:
            groups[f['raf']['time']].append(f)
    duplicates = [g for g in groups.values() if len(g) > 1]
    owner_counts = Counter(f.get('owner', 'unmapped') for f in fs)
    caller_counts = Counter()
    if symbols:
        attest_stack(t, fs + (proof.get('tail') or {}).get('submits', []), symbols)
        for f in fs:
            if f.get('owner') == 'repaint-coalescer' and f['scheduledPath']:
                names = [part[0] for part in f['scheduledPath']]
                caller_counts['paint-side' if any('::paint_editor' in name for name in names)
                              else 'inner-painted-wake' if any('CkInner::repaint' in name for name in names)
                              else 'other'] += 1
    if label == 'a-replay':
        a = [clock_ms(f)['A'] for f in fs if 'A' in clock_ms(f)]
        j = next(i for i, ms in enumerate(a) if ms < 60)
        assert a[-1] >= 790 and all(a <= b for a, b in zip(a[j:], a[j+1:])), a
    result = dict(rep=rep, phase=label, elapsedMs=round(t['ended']-t['began'], 3),
                  targetSpanMs=round(fs[-1]['end']-fs[0]['end'], 3) if fs else None,
                  rAF=len(t['raf']), submits=len(fs), timestampsWithSubmit=len(groups),
                  duplicateTimestamps=len(duplicates), outsideRaf=sum(not f['raf'] for f in fs),
                  **transition(label, fs + (proof.get('tail') or {}).get('submits', [])),
                  ownerCounts=dict(owner_counts), scheduleCounts=dict(caller_counts),
                  finalClocksMs=clock_ms(fs[-1]) if fs else {}, pixels=proof['pixels'])
    return result, duplicates


def compare(before, after, before_names, after_names):
    dirs = dict(before=before, after=after, beforeNamed=before_names, afterNamed=after_names)
    env = {name: read(path/'environment.json') for name, path in dirs.items()}
    for name, e in env.items():
        assert e['hashes'] == env['before']['hashes'], name
        assert e['browser']['version']['product'] == env['before']['browser']['version']['product']
        assert e['page']['viewport'] == env['before']['page']['viewport'] == [1298, 1029, 2]
        assert e['page']['unmaskedRenderer'] == env['before']['page']['unmaskedRenderer']
        assert e['build']['canvaskit_sha256'] == env['before']['build']['canvaskit_sha256']
        assert e['stage']['probeSha256'] == env['before']['stage']['probeSha256']
    results = {}
    for name, folder in dirs.items():
        assert read(folder/'passed.json')['repeats'] == 3, name
        named = name.endswith('Named')
        symbols = None
        if named:
            raw = (folder/'symbols.json').read_bytes()
            assert hashlib.sha256(raw).hexdigest() == env[name]['stage']['symbolsSha256']
            symbols = json.loads(raw)
        results[name] = []
        for rep in range(1, 4):
            for label in PHASES:
                value, duplicate = row(folder, rep, label, symbols)
                results[name].append(value)
                if label == 'closed-idle':
                    assert value['submits'] == 0, (name, rep, label)
                elif label in ('a-replay', 'a-to-b', 'b-to-a'):
                    if name.startswith('before'):
                        assert len(duplicate) > 25, (name, rep, label, len(duplicate))
                        if named:
                            assert all(Counter(f['owner'] for f in g) == {
                                'repaint-coalescer': 1, 'direct-preview-pump': 1} for g in duplicate)
                            assert value['scheduleCounts'].get('paint-side', 0) > 25, value
                    else:
                        assert not duplicate and value['outsideRaf'] == 0, (name, rep, label)
                        if named:
                            assert set(value['ownerCounts']) == {'repaint-coalescer'}, value
                elif label == 'b-settled':
                    assert not duplicate and value['outsideRaf'] == 0, (name, rep, label)
        if name == 'afterNamed':
            for label in ('deck-enter', 'deck-reopen'):
                trace = read(folder/'deck'/(label+'.json'))['trace']
                attest_stack(trace, trace['submits'], symbols)
                pressed = next(e['entry'] for e in trace['events'] if e['type'] == 'mousedown' and e['trusted'])
                entered = [f for f in trace['submits'] if f['begin'] >= pressed]
                assert entered and all(f['owner'] == 'repaint-coalescer' for f in entered), label
                assert len({f['raf']['time'] for f in entered}) == len(entered), label
    for rep in range(1, 4):
        for phase, keys in (('a-replay', ('bg', 'aShader', 'aNear', 'aFar')),
                            ('b-settled', ('bg', 'bMask')),
                            ('b-to-a', ('bg', 'aShader', 'bound', 'local'))):
            pixel_sets = [{k: row['pixels'][k] for k in keys}
                          for runs in results.values() for row in runs if row['rep'] == rep and row['phase'] == phase]
            assert all(v == pixel_sets[0] for v in pixel_sets), (rep, phase, pixel_sets)
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for dest in ('output', 'before', 'after', 'before_named', 'after_named'):
        parser.add_argument(dest, type=Path)
    args = parser.parse_args()
    data = compare(args.before, args.after, args.before_named, args.after_named)
    args.output.mkdir(parents=True, exist_ok=True)
    (args.output/'summary.json').write_text(json.dumps(data, indent=2) + '\n')
    with (args.output/'per-phase.csv').open('w', newline='') as stream:
        fields = ['build', 'rep', 'phase', 'elapsedMs', 'targetSpanMs', 'rAF', 'submits', 'timestampsWithSubmit',
                  'duplicateTimestamps', 'outsideRaf', 'incomingFirstMs', 'incomingLastDualMs', 'frozenOutgoingMs',
                  'incomingFirstSoloMs', 'firstSoloAfterFirstDualMs']
        writer = csv.DictWriter(stream, fieldnames=fields, extrasaction='ignore')
        writer.writeheader()
        for build, rows in data.items():
            writer.writerows(dict(build=build, **row) for row in rows)
            for phase in PHASES:
                trials = [t for t in rows if t['phase'] == phase]
                print(build, phase, [t['submits'] for t in trials], '/', [t['rAF'] for t in trials],
                      'duration median ms', round(statistics.median(t['elapsedMs'] for t in trials), 3))


if __name__ == '__main__':
    main()
