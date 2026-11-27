#!/usr/bin/env python3
"""Analyze the R11 measurement, R19 attribution/GL and first-pixel lanes."""
import argparse
import hashlib
import json
import math
from bisect import bisect_left
from collections import Counter
from pathlib import Path


def read(path):
    return json.loads(path.read_text())


def gaps(seq):
    return [b-a for a, b in zip(seq, seq[1:])]


def pct(values):
    series = sorted(values)
    n = len(series)
    return {'n': n, **{f'p{p}': round(series[math.ceil(p*n/100)-1], 4) if n else None
                       for p in (50, 95, 99)}}


def traces(root):
    found = [read(path) for path in sorted(root.glob('glass-masks-drag-*/trace.json'))]
    assert len(found) == 3, root
    return found


def stock(root):
    runs = []
    for d in traces(root):
        t = d['trace']
        assert not d['failures']
        ends = [f['endMs'] for f in t['draws']]
        entries = [e for e in t['inputs'] if e['type'] == 'mousemove' and e['buttons'] == 1 and e['trusted']]
        impacts = [(e, bisect_left(ends, e['enteredMs'])) for e in entries]
        inputs_by_submit = Counter(i for _, i in impacts if i < len(ends))
        runs.append({
            'rep': d['rep'], 'sent': len(d['driver']), 'received': len(entries),
            'submits': len(ends), 'rafCount': len(t['raf']),
            'submitsWithMultipleMousemoves': sum(n >= 2 for n in inputs_by_submit.values()),
            'series': {
                'rAF': gaps([o['timestamp'] for o in t['raf']]),
                'submit': gaps(ends),
                'bridge': [f['endMs']-f['startMs'] for f in t['draws']],
                'flushCPU': [f['endMs']-f['endCallMs'] for f in t['draws']],
                'eventDispatch': [e['enteredMs']-e['eventMs'] for e in entries],
                'handlerToNextSubmit': [ends[i]-e['enteredMs'] for e, i in impacts if i < len(ends)],
                'domTimeToNextSubmit': [ends[i]-e['eventMs'] for e, i in impacts if i < len(ends)],
            }
        })
    pooled = {k: pct([s for r in runs for s in r['series'][k]]) for k in runs[0]['series']}
    for r in runs:
        r['metrics'] = {k: pct(v) for k, v in r.pop('series').items()}
    idle = [len(read(f)['trace']['draws']) for f in sorted(root.glob('glass-masks-idle-*/trace.json'))]
    assert idle == [0, 0, 0]
    model = read(root/'environment.json')
    return {'runs': runs, 'pooled': pooled, 'idleSubmits': idle, 'build': model['build']['git']}


def attribution(root):
    wasm_map = (root/'symbols.json').read_bytes()
    manifest = read(root/'probe.json')['releaseStage']
    assert hashlib.sha256(wasm_map).hexdigest() == manifest['symbolsSha256']
    symbols = json.loads(wasm_map)
    runs = []
    for d in traces(root):
        t = d['trace']['r19']
        m = [e for e in t['inputs'] if e['type'] == 'mousemove' and e['buttons'] == 1 and e['trusted']]
        p = {e['eventAt']: e for e in t['pointers'] if e['type'] == 'pointermove' and e['buttons'] == 1}
        paired = [(e, p[e['eventAt']]) for e in m if e['eventAt'] in p]
        fractional_aliases = [b for (a, pa), (b, pb) in zip(paired, paired[1:]) if
                              pa['offset'] != pb['offset'] and a['offset'] == b['offset']]
        accepted = [e for e in m if e['armed']]
        # An already pending input repaint is not a no-op. Keep those distinct
        # from the repeated compatibility coordinates with no wake at all.
        aliases_no_request = [e for e in fractional_aliases if not e['armed'] and not e['pendingAtEntry']]
        gap_ends = [(a['submit'], b['raf']['enteredAt']) for a, b in zip(t['draws'], t['draws'][1:])
                    if a['raf'] and b['raf'] and b['raf']['time']-a['raf']['time'] > 25]
        gap_with_alias = sum(any(lo < e['started'] < hi for e in aliases_no_request) for lo, hi in gap_ends)
        stack_names = lambda i: [symbols[str(fn)] for fn, _ in t['owners']['stacks'][i] if str(fn) in symbols] if i is not None else []
        assert len(t['draws']) == len(t['owners']['submits'])
        frame_path = Counter()
        for f in t['owners']['submits']:
            names = stack_names(f['stack'])
            frame_path['coalescer' if any('repaint_coalescer::schedule_frame' in n for n in names)
                       else 'other'] += 1
        accepted_requests = {r['id']: r for r in t['requests']}
        delays = [r['calledAt']-r['at'] for e in accepted for i in e['armed']
                  if (r := accepted_requests[i]).get('calledAt') is not None]
        assert all(f.get('glass', {}).get('rasterized') for f in t['draws'])
        assert all(f['effects']['drawTextureShader']['declined'] == 0 for f in t['draws'])
        motions = [f['glass']['rect'][0] for f in t['draws']]
        runs.append({
            'rep': d['rep'], 'mouse': len(m), 'pointer': len(p), 'paired': len(paired),
            'coalescedPointerEntries': sum(max(0, len(e.get('coalesced', []))-1) for e in p.values()),
            'fractionalAliases': len(fractional_aliases), 'aliasWithoutArmOrPending': len(aliases_no_request),
            'aliasesArmingFrame': sum(bool(e['armed']) for e in fractional_aliases),
            'moveWithPendingAtEntry': sum(bool(e['pendingAtEntry']) for e in m),
            'moveArmingFrame': len(accepted), 'multiTickGaps': len(gap_ends),
            'multiTickGapsWithUnarmedAlias': gap_with_alias, 'owners': dict(frame_path),
            'gestureHandlerMs': pct([e['ended']-e['started'] for e in m]),
            'requestToCallbackMs': pct(delays),
            'textureCallsCpuMs': {k: pct([f['effects'][k]['cpuMs'] for f in t['draws']])
                                  for k in ('beginTextureLayer', 'drawTextureShader', 'finishTextureLayer')},
            'geometry': {'before': motions[0], 'after': motions[-1], 'distinct': len(set(motions))},
        })
    return runs


def gpu(root):
    runs = []
    for d in traces(root):
        t = d['trace']['r19']
        queries = [f for f in t['draws'] if 'nanoseconds' in f.get('gpu', {})]
        by_alignment = {'integerDeviceX': [], 'fractionalDeviceX': []}
        dpr = read(root/'environment.json')['page']['viewport'][2]
        for f in queries:
            device_x = f['glass']['rect'][0] * dpr
            aligned = abs(device_x-round(device_x)) < .003  # bridge f32 tolerance
            by_alignment['integerDeviceX' if aligned else 'fractionalDeviceX'].append(
                f['gpu']['nanoseconds']/1e6)
        runs.append({'rep': d['rep'], 'supported': t['gpuSupported'], 'submitted': len(t['draws']),
                     'valid': len(queries), 'gpuMs': pct([f['gpu']['nanoseconds']/1e6 for f in queries]),
                     'queryReadyObservedMs': pct([f['gpu']['readyAt']-f['submit'] for f in queries]),
                     'byDeviceXAlignment': {k: pct(v) for k, v in by_alignment.items()}})
    return runs


def quality(root):
    samples = []
    assert read(root/'complete.json')['repeats'] == 3
    for q in sorted(root.glob('trial-*/trace.json')):
        d = read(q)
        t = d['trace']
        down = next(e for e in t['inputs'] if e['type'] == 'mousedown' and e['trusted'])
        first_move = next(e for e in t['inputs'] if e['type'] == 'mousemove' and e['buttons'] == 1)
        first_geometry = next(f for f in t['draws'] if abs(f['glass']['rect'][0] - d['originalX']) > 0.25)
        color = lambda a, b: a and all(abs(x-y) <= 5 for x, y in zip(a, b))
        first_material = next((p for f in t['draws'] for p in f['pixels'][:1] if color(p['rgb'], [80, 224, 152])), None)
        late_material = next((p for f in t['draws'] for p in f['pixels'][1:2] if color(p['rgb'], [16, 34, 64])), None)
        assert color(d['initialPixels'][0], [16, 34, 64]) and first_material and late_material
        assert abs(d['finalX']-d['originalX']-108) < 1 and abs(d['undoX']-d['originalX']) < .1
        assert not d['idle']['draws']
        def after(t0):
            return round(t0-down['eventAt'], 3)
        samples.append({
            'case': q.parent.name, 'initialPixels': d['initialPixels'],
            'pressToFirstSubmitMs': after(t['draws'][0]['submit']),
            'firstMoveToGeometrySubmitMs': round(first_geometry['submit']-first_move['eventAt'], 3),
            'pressToGeometrySubmitMs': after(first_geometry['submit']),
            'pressToProbePixelReadMs': after(first_material['after']) if first_material else None,
            'pressToFarProbePixelReadMs': after(late_material['after']) if late_material else None,
            'geometry': [d['originalX'], d['finalX'], d['undoX']], 'idleSubmits': len(d['idle']['draws']),
        })
    assert len(samples) == 3
    return samples


def play(root):
    assert read(root/'passed.json')['repeats'] == 3
    result = {}
    for phase in ('a-replay', 'a-to-b', 'b-settled', 'b-to-a', 'closed-idle'):
        result[phase] = []
        for folder in sorted(root.glob('trial-*')):
            shot = read(folder/(phase+'.json'))
            trace = shot['trace']
            frames = trace['submits'] + (shot.get('tail') or {}).get('submits', [])
            assert all(f['raf'] for f in frames), phase
            assert len({f['raf']['time'] for f in frames}) == len(frames), phase
            result[phase].append({'submits': len(trace['submits']), 'rAF': len(trace['raf'])})
    return result


def native(root):
    summary = {}
    for mode in ('idle', 'pan', 'drag', 'zoom'):
        cases = [read(path) for path in sorted(root.glob(f'glass-masks-{mode}-*/trace.json'))]
        assert len(cases) == 3 and all(not t['failures'] for t in cases)
        frames = [f for case in cases for f in case['frames']]
        summary[mode] = {'inputCpu': pct([f['input_ms'] for f in frames]) if mode != 'idle' else None,
                         'paintCpu': pct([f['paint_ms'] for f in frames])}
    return summary


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('root', type=Path)
    parser.add_argument('output', type=Path)
    parser.add_argument('--before-only', action='store_true')
    args = parser.parse_args()
    summary = {}
    for variant in ['before'] if args.before_only else ['before', 'after']:
        legs = {}
        for case, analyze in (('stock', stock), ('attribution', attribution), ('gpu', gpu), ('quality', quality)):
            legs[case] = analyze(args.root/f'{variant}-{case}')
        summary[variant] = legs
    if not args.before_only:
        before, after = [read(args.root/f'{variant}-stock/environment.json') for variant in ('before', 'after')]
        for key in ('viewport', 'backing', 'unmaskedRenderer'):
            assert before['page'][key] == after['page'][key], key
        assert before['hashes'] == after['hashes']
        assert before['build']['canvaskit_sha256'] == after['build']['canvaskit_sha256']
        assert before['browser']['version']['product'] == after['browser']['version']['product']
        assert all(r['aliasWithoutArmOrPending'] > 0 for r in summary['before']['attribution'])
        assert all(r['aliasWithoutArmOrPending'] == 0 for r in summary['after']['attribution'])
        summary['r15Play'] = play(args.root/'r15-play')
        if (args.root/'native').is_dir():
            summary['nativeRaster'] = native(args.root/'native')
    args.output.write_text(json.dumps(summary, indent=2) + '\n')
    for label, values in ((k, v) for k, v in summary.items() if 'stock' in v):
        print(label, 'unmodified R11 metrics', values['stock']['pooled'])


if __name__ == '__main__':
    main()
