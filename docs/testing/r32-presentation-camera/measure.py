#!/usr/bin/env python3
"""Measure actual Chrome composited board pixels, not CSS or a simulated clock."""
import argparse
from functools import lru_cache
from hashlib import sha256
import importlib.util
import json
from math import sqrt
from pathlib import Path
import re
from statistics import median

ROOT = Path(__file__).resolve().parents[3]
SPEC = importlib.util.spec_from_file_location('pixel_parser', ROOT/'scripts/r5-inspector/inspect-pixels.py')
PIXELS = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PIXELS)
PICTURES = {}


def picture(path, viewport):
    digest = sha256(path.read_bytes()).hexdigest()
    key = digest, tuple(viewport)
    if key not in PICTURES:
        PICTURES[key] = board_rect(path, *viewport[:2])
    return PICTURES[key]


def board_rect(path, css_w, css_h):
    (w, h), pixel = PIXELS.png(path)
    sx, sy = css_w/w, css_h/h
    cx, cy = w//2, h//2
    white = lambda p: min(p) >= 248 and max(p)-min(p) < 3
    gray = lambda p: all(abs(v-204) <= 2 for v in p)
    if not white(pixel(cx, cy)):
        return None

    def span(center, limit, get):
        left, right = center, center+1
        while left and white(get(left-1)):
            left -= 1
        while right < limit and white(get(right)):
            right += 1
        return left, right

    y0, y1 = span(cy, h, lambda y: pixel(cx, y))
    cap = y0+(y1-y0)//10
    x0, x1 = span(cx, w, lambda x: pixel(x, cap))
    bw, bh = (x1-x0)*sx, (y1-y0)*sy
    if not bh or min(bw, bh) < 120 or abs(bw/bh-640/420) > .035:
        # Covers the frames where content isn't centered, the center is
        # obstructed, or the visible panel is clipped by the window.
        return None
    at = lambda x, y: pixel(int(x0+(x1-x0)*x/640), int(y0+(y1-y0)*y/420))
    a, b = at(168, 140), at(472, 255)
    slide = 'A' if gray(a) and white(b) else 'B' if white(a) and gray(b) else None
    if not slide:
        return None
    edges = [x0*sx, y0*sy, x1*sx, y1*sy]
    return {'edges': [round(v, 3) for v in edges], 'center': [round((edges[d]+edges[d+2])/2, 3) for d in range(2)],
            'scaleXY': [round(bw/640, 6), round(bh/420, 6)],
            'scale': round((640*bw+420*bh)/(640**2+420**2), 6), 'slide': slide,
            'framePixels': [w, h], 'cssPerSamplePixel': [round(sx, 3), round(sy, 3)], 'markers': [a, b]}


def ms(v):
    return round(v, 3)


def from_cast(case, trace, frame):
    before = trace['before']['viewport']
    viewport = [frame.get('deviceWidth',before[0]),frame.get('deviceHeight',before[1]),before[2]]
    return {'png': frame['path'], 'box': picture(case/frame['path'], viewport),
            'at': ms(frame['timestamp']*1000-trace['origin']) if frame.get('timestamp') else None,
            'sourceMonotonic': frame.get('monotonicTimestamp')}


def bounded_input(events):
    return [e for e in events if e['trusted'] and e['type'] in ('mousedown', 'mouseup', 'click', 'keydown')]


def measure_run(run):
    result = {}
    for case in sorted(run.glob('*/trace.json')):
        folder = case.parent
        trace = json.loads(case.read_text())
        inputs = bounded_input(trace['events'])
        first_action = next((e for e in inputs if e['type'] in ('mouseup', 'click', 'keydown')), None)
        t0 = first_action['timestamp'] if first_action else None
        settle = folder.with_suffix('.png')
        rows = [from_cast(folder, trace, f) for f in trace['screencast']]
        gaps = [b['at']-a['at'] for a,b in zip(rows, rows[1:]) if a['at'] is not None and b['at'] is not None]
        viewport = trace['after']['viewport']
        result[folder.name] = {
            'viewport': viewport, 'input': inputs, 'firstAction': first_action,
            'perfOrigin': trace['origin'], 'reduced': trace['after']['reduced'],
            'rafCount': len(trace['frames']), 'castCount': len(rows),
            'castGap': [ms(median(gaps)), ms(max(gaps))] if gaps else None,
            'focus': [trace['before']['focus'], trace['after']['focus']],
            'settled': picture(settle, viewport) if settle.is_file() else None,
            'frames': [{**r, 'afterInput': ms(r['at']-t0) if t0 is not None and r['at'] is not None else None}
                       for r in rows],
        }
    for case, leg in result.items():
        match = re.fullmatch(r'(actual|fit)-(\d+)',case)
        if not match or not leg['settled']:
            continue
        direction, n = match[1], int(match[2])
        earlier = f'actual-{n}' if direction=='fit' else ('enter' if n==1 else f'fit-{n-1}')
        if not result.get(earlier,{}).get('settled'):
            continue
        a, b = result[earlier]['settled'], leg['settled']
        assert a['slide']==b['slide'] and a['scale']!=b['scale'], (run,case,a,b)
        leg['start'] = a
        useful = [r for r in leg['frames'] if r['box'] and r['afterInput'] is not None
                  and r['box']['slide']==a['slide']]
        pre = [r['box']['scale'] for r in useful if r['afterInput']<0]
        end = [r['box']['scale'] for r in useful if r['afterInput']>540]
        # Normalize within the cast's own resolution. In the narrow 100%
        # case the downsampled white edge is 2 CSS px inside the full PNG
        # on both axes. This is a stable measurement bias, not overshoot.
        a_scale, b_scale = median(pre) if pre else a['scale'], median(end) if end else b['scale']
        if abs(a_scale-b_scale) < .01:
            # Quiet/reference legs or no captured start. Keep raw rows and
            # compare against the independent full DPR endpoints instead.
            a_scale, b_scale = a['scale'], b['scale']
        for r in useful:
            r['progress'] = round((r['box']['scale']-a_scale)/(b_scale-a_scale),6)
        # A cast is usually ~2 CSS px/pixel. Suppress variation smaller
        # than one cast pixel, and record the size of that exclusion.
        tol = max((r['box']['cssPerSamplePixel'][0] / 640 for r in useful), default=0)/abs(b_scale-a_scale)
        moving = [r for r in useful if r['afterInput']>=0 and tol < r['progress'] < 1-tol]
        within_target = [r for r in useful if r['afterInput']>=0 and abs(1-r['progress'])<=tol]
        after_start = [r for r in useful if r['afterInput']>=0 and r['progress']>=1-tol]
        const_center = [(r['box']['center'][0]-b['center'][0], r['box']['center'][1]-b['center'][1]) for r in moving]
        leg['motion'] = {
            'castStartAndTargetScale': [round(a_scale,6),round(b_scale,6)],
            'firstAfterInputMs': next((r['afterInput'] for r in useful if r['afterInput']>=0),None),
            'castThresholdProgress': round(tol,4), 'intermediate': len(moving),
            'firstAndLastIntermediateMs': [moving[0]['afterInput'],moving[-1]['afterInput']] if moving else None,
            'gapRangeDuringMotionMs': [ms(min(g)),ms(max(g))] if len(moving)>1 and
            (g := [y['afterInput']-x['afterInput'] for x,y in zip(moving,moving[1:])]) else None,
            'firstNearTargetMs': within_target[0]['afterInput'] if within_target else None,
            'overshootFrames': sum(r['progress']>1+tol for r in after_start),
            'maxOffsetFromCenter': [ms(max(abs(v[d]) for v in const_center)) for d in range(2)] if const_center else None,
        }
    return result


@lru_cache(maxsize=None)
def normalized(t, duration, lag):
    return min(1,max(0,(t-lag)/duration))


def prediction(name, t, duration, lag):
    x = normalized(t,duration,lag)
    if isinstance(name,int):
        return 1-(1-x)**name
    if name == 'expo':
        return (1-2**(-10*x))/(1-2**(-10))
    assert name=='critical'
    return (1-(1+8*x)*2.718281828459045**(-8*x))/(1-9*2.718281828459045**(-8))


def errors(points, name, duration, lag):
    return [prediction(name,t,duration,lag)-y for t,y in points]


def rmse(errors):
    return sqrt(sum(x*x for x in errors)/len(errors))


def fits(runs):
    legs = {f'{run}/{name}': [(r['afterInput'],r['progress']) for r in leg['frames']
                             if r.get('afterInput') is not None and 0<=r['afterInput']<=470 and 'progress' in r]
            for run,cases in runs.items() if run.startswith('pen-') and run.endswith('-motion')
            for name,leg in cases.items() if 'motion' in leg and leg['motion']['intermediate']>=4}
    # Equal weight for each leg, as screencast spacing and lost frames vary.
    groups = {'combined':legs, 'wide':{k:v for k,v in legs.items() if 'wide' in k},
              'narrow':{k:v for k,v in legs.items() if 'narrow' in k},
              'to100':{k:v for k,v in legs.items() if '/actual-' in k},
              'toFit':{k:v for k,v in legs.items() if '/fit-' in k}}
    result = {}
    for group, series in groups.items():
        if not series:
            continue
        candidates = []
        all_points = [p for leg in series.values() for p in leg]
        for name in (1,2,3,4,5,'expo','critical'):
            def loss(d, lag):
                return sum(rmse(errors(leg,name,d,lag))**2 for leg in series.values())/len(series)
            _,d,lag = min((loss(d,l),d,l) for d in range(120,651,5) for l in range(0,39,3))
            e = errors(all_points,name,d,lag)
            candidates.append({'basis':name,'durationMs':d,'lagMs':lag,'legBalancedRmse':round(sqrt(loss(d,lag)),5),
                               'maxAbsError':round(max(map(abs,e)),5)})
            normalized.cache_clear()
        result[group] = {'legs':len(series),'points':len(all_points),'candidates':candidates}
    return result


def main():
    arg = argparse.ArgumentParser(description=__doc__)
    arg.add_argument('output',type=Path)
    arg.add_argument('runs',type=Path,nargs='+')
    arg.add_argument('--skip-fit',action='store_true')
    opts = arg.parse_args()
    result = {p.name:measure_run(p) for p in opts.runs}
    # One line per case instead of expanding a large per-frame array.
    out = {k: '{\n'+',\n'.join(f'    {json.dumps(n)}: {json.dumps(v,separators=(",",":"))}' for n,v in rows.items())+'\n  }'
           for k,rows in result.items()}
    if not opts.skip_fit:
        out['fits'] = json.dumps(fits(result),separators=(',',':'))
    opts.output.write_text('{\n'+',\n'.join(f'  {json.dumps(k)}: {v}' for k,v in out.items())+'\n}\n')


if __name__=='__main__':
    main()
