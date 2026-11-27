#!/usr/bin/env python3
"""Recalculate the reported nearest-rank percentiles from raw R11 traces."""
import argparse
import csv
import json
import math
from bisect import bisect_left
from collections import defaultdict
from pathlib import Path


def differences(times):
    return [b - a for a, b in zip(times, times[1:])]


def percentiles(samples):
    ordered = sorted(samples)
    n = len(ordered)
    return {'n': n, **{f'p{p}': round(ordered[math.ceil(p*n/100) - 1], 4) if n else None
                        for p in (50, 95, 99)}}


def measured_inputs(data):
    mode = data['mode']
    return [e for e in data['trace']['inputs'] if e['trusted'] and (
        (mode in ('pan', 'pixel-latency') and e['type'] == 'mousemove' and e['buttons'] == 4)
        or (mode == 'drag' and e['type'] == 'mousemove' and e['buttons'] == 1)
        or (mode == 'zoom' and e['type'] == 'wheel' and e.get('ctrl'))
        or (mode.startswith('play') and e['type'] == 'mouseup'))]


def from_web(data):
    trace = data['trace']
    paints = trace['draws']
    ends = [d['endMs'] for d in paints]
    inputs = measured_inputs(data)
    if data['mode'] == 'pixel-latency':
        changed = next((p for p in data['pixels']['samples'] if p['changed']), None)
        if not inputs or not changed:
            return {'event_to_changed_pixel_ms': [], 'changed_pixel_readback_ms': []}, {'inputs': len(inputs)}
        inp = inputs[0]['enteredMs']
        if changed['submitMs'] < inp:
            raise ValueError('a different frame changed the pixel before the measured input')
        return {
            'event_to_changed_pixel_ms': [changed['endMs'] - inp],
            'dom_time_to_changed_pixel_ms': [changed['endMs'] - inputs[0]['eventMs']],
            'event_to_changed_pixel_submit_ms': [changed['submitMs'] - inp],
            'changed_pixel_readback_ms': [changed['endMs'] - changed['startMs']],
        }, {'inputs': 1}

    next_paint = []
    dom_to_paint = []
    for event in inputs:
        i = bisect_left(ends, event['enteredMs'])
        if i < len(ends):
            next_paint.append(ends[i] - event['enteredMs'])
            dom_to_paint.append(ends[i] - event['eventMs'])
    return {
        'raf_ms': differences([d['timestamp'] for d in trace['raf']]),
        'target_submit_gap_ms': differences(ends),
        'bridge_cpu_ms': [d['endMs'] - d['startMs'] for d in paints],
        'end_frame_cpu_ms': [d['endMs'] - d['endCallMs'] for d in paints],
        'dom_time_to_listener_ms': [e['enteredMs'] - e['eventMs'] for e in inputs],
        'event_to_next_submit_ms': next_paint,
        'dom_time_to_next_submit_ms': dom_to_paint,
        'scheduled_input_gap_ms': differences([d['dispatchMs'] for d in data.get('driver', [])]),
    }, {
        'span_ms': round(trace['endedMs'] - trace['startedMs'], 3),
        'raf': len(trace['raf']), 'draws': len(paints), 'inputs': len(inputs),
        'unique_move_points': len({(e['x'], e['y']) for e in inputs if e['type'] == 'mousemove'}),
        'sent_ticks': len(data.get('driver', [])),
        'textures': sum(d['calls'].get('beginTextureLayer', 0) for d in paints),
        'texture_shader_draws': sum(d['calls'].get('drawTextureShader', 0) for d in paints),
        'shader_fills': sum(d['calls'].get('fillRoundRectShader', 0) for d in paints),
        'declined_textures': sum(d['declinedTextures'] for d in paints),
        'declined_shaders': sum(d['declinedShaders'] for d in paints),
    }


def from_native(data):
    fs = data['frames']
    active = data['active']['checks']
    return {
        'input_cpu_ms': [f['input_ms'] for f in fs] if data['mode'] != 'idle' else [],
        'raster_cpu_ms': [f['paint_ms'] for f in fs],
        'input_plus_raster_cpu_ms': [f['input_ms'] + f['paint_ms'] for f in fs],
    }, {
        'draws': len(fs), 'handled_ticks': sum(bool(f['handled']) for f in fs),
        'hot': sum(bool(f['viewport_hot']) for f in fs),
        'cache_delta': [a-b for a, b in zip(fs[-1]['cache'], data['cache_before'])],
        'last_active_effect_probes': active,
        'last_active_probe_mismatches': [p['label'] for p in active if
            any(abs(a-b) > 5 for a, b in zip(p['observed'], p['expected']))],
    }


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--require-full', action='store_true', help='Verify all default trials are present')
    p.add_argument('output', type=Path)
    p.add_argument('raw_root', type=Path, nargs='+')
    args = p.parse_args()
    rows, audits, pooled = [], [], defaultdict(list)
    for root in args.raw_root:
        paths = sorted(root.glob('*/trace.json'))
        if not paths:
            p.error(f'No trace.json files in {root}')
        for path in paths:
            data = json.loads(path.read_text())
            native = 'frames' in data
            channel = 'native-raster' if native else 'chrome-canvaskit'
            series, counts = from_native(data) if native else from_web(data)
            key = (channel, data['name'], data['mode'])
            raw = str(Path(root.name) / path.relative_to(root))
            audit = dict(zip(('channel', 'scene', 'mode'), key), rep=data['rep'], raw=raw,
                         failures=data.get('failures', []), **counts)
            audits.append(audit)
            for metric, samples in series.items():
                pooled[(*key, metric)].extend(samples)
                rows.append({k: audit[k] for k in ('channel', 'scene', 'mode', 'rep', 'raw')}
                            | {'metric': metric} | percentiles(samples))

    if args.require_full:
        workload = json.loads(Path(__file__).with_name('workload.json').read_text())
        scenes = workload['scenes']
        gestures = ('idle', 'pan', 'drag', 'zoom')
        repeats = range(1, workload['repetitions'] + 1)
        expected = {('chrome-canvaskit', scene, mode, rep) for scene in scenes
                    for mode in (*gestures, 'pixel-latency') for rep in repeats}
        expected |= {('chrome-canvaskit', 'routed', mode, rep)
                     for mode in ('play-a-replay', 'play-a-to-b', 'play-b-settled') for rep in repeats}
        expected |= {('native-raster', scene, mode, rep) for scene in scenes
                     for mode in gestures for rep in repeats}
        observed = {(r['channel'], r['scene'], r['mode'], r['rep']) for r in audits}
        if expected != observed or len(observed) != len(audits) or any(r['failures'] for r in audits):
            p.error(f'Incomplete or failed trials. Missing {sorted(expected-observed)}, '
                    f'unexpected {sorted(observed-expected)}, '
                    f'duplicates {len(audits)-len(observed)}, endpoint failures '
                    f'{sum(bool(r["failures"]) for r in audits)}')

    aggregate = [dict(zip(('channel', 'scene', 'mode', 'metric'), key)) | percentiles(samples)
                 for key, samples in sorted(pooled.items())]
    args.output.mkdir(parents=True, exist_ok=True)
    with (args.output / 'per-run.csv').open('w', newline='') as file:
        writer = csv.DictWriter(file, list(rows[0]))
        writer.writeheader()
        writer.writerows(rows)
    (args.output / 'summary.json').write_text(json.dumps({'aggregate': aggregate, 'runs': audits}, indent=2) + '\n')
    print(f'{len(audits)} traces, {len(rows)} per-run metric rows, {len(aggregate)} pooled series')


if __name__ == '__main__':
    main()
