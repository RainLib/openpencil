#!/usr/bin/env python3
"""Recompute visible board and marker trajectories from real composited PNGs."""
import argparse
import importlib.util
import json
from pathlib import Path
from statistics import median


root = Path(__file__).resolve().parents[3]
spec = importlib.util.spec_from_file_location('pixels', root/'scripts/r5-inspector/inspect-pixels.py')
pixels = importlib.util.module_from_spec(spec)
spec.loader.exec_module(pixels)
CSS_W, CSS_H = 1298, 1029


def picture(path):
    (w, h), point = pixels.png(path)
    sx, sy = CSS_W/w, CSS_H/h
    cx, cy = w//2, h//2
    white = lambda p: min(p) >= 248 and max(p) - min(p) < 3
    if not white(point(cx,cy)):
        return {'size': [w,h], 'pose': 'non-centered', 'center': point(cx,cy)}

    def limits(lo, hi, max_size, at):
        while lo and white(at(lo-1)):
            lo -= 1
        while hi < max_size and white(at(hi)):
            hi += 1
        return lo, hi

    y0,y1 = limits(cy,cy+1,h,lambda y:point(cx,y))
    # Both markers leave the central vertical axis and the top 10% of the
    # board clear. The right-hand marker crosses the screen center *row*.
    cap = y0+(y1-y0)//10
    x0,x1 = limits(cx,cx+1,w,lambda x:point(x,cap))
    bw,bh = x1-x0,y1-y0
    at = lambda dx,dy: point(int(x0+bw*dx),int(y0+bh*dy))
    a,b = at(168/640,140/420), at(472/640,255/420)
    grey = lambda p: all(abs(v-204) <= 2 for v in p)
    valid = bw*sx >= 230 and bh*sy >= 120 and abs((bw*sx)/(bh*sy)-640/420) <= .035
    pose = ('A' if grey(a) and white(b) else 'B' if white(a) and grey(b) else 'other') if valid else 'non-centered'
    bounds = [round(v,2) for v in (x0*sx,y0*sy,x1*sx,y1*sy)]
    return {'size': [w,h], 'pose': pose, 'bounds': bounds, 'widthCss': round(bw*sx,2),
            'heightCss': round(bh*sy,2), 'samples': [a,b]}


def read_case(dir):
    raw = json.loads((dir/'trace.json').read_text())
    inp = next(e for e in raw['events'] if e['trusted'] and e['type'] in ('click','keydown'))
    rows = []
    for f in raw['screencast']:
        rows.append({**picture(dir/f['path']), 'png': f['path'], 'epochTimestamp': f.get('timestamp'),
                     'receivedAt': f.get('receivedAt')})
    for row in rows:
        if rows[0]['epochTimestamp'] is not None and row['epochTimestamp'] is not None:
            row['castOffsetMs'] = round((row['epochTimestamp']-rows[0]['epochTimestamp'])*1000,2)
    terminal = dir.parent/(dir.name+'.png')
    if not terminal.is_file():
        terminal = dir.parent/(dir.name+'-settled.png')
    stable = picture(terminal) if terminal.is_file() else None
    both = [r for r in rows if r['pose'] in ('A','B') and 'castOffsetMs' in r]
    changes = []
    for r in both:
        if not changes or r['pose'] != changes[-1]:
            changes.append(r['pose'])
    clock = [r['castOffsetMs'] for r in rows if 'castOffsetMs' in r]
    intervals = [round(b-a,2) for a,b in zip(clock,clock[1:])]
    return {
        'action': {k: inp[k] for k in ('type','key','target','focus','trusted','x','y') if k in inp},
        'focus': [raw['before']['focus'],raw['after']['focus']], 'viewport': raw['after']['viewport'],
        'zoom': raw['after']['zoom'], 'paintedSlideSequence': changes,
        'castIntervalsMs': {'median': median(intervals), 'max': max(intervals)} if intervals else None,
        'castFrames': rows, 'settledScreenshot': stable,
        'controlsAfter': [[c['label'],c['disabled']] for c in raw['after']['controls']
                          if c['label'] and any(k in c['label'] for k in ('slide','zoom','Zoom','resent','Actual'))],
    }


def main():
    arg = argparse.ArgumentParser(description=__doc__)
    arg.add_argument('output',type=Path)
    arg.add_argument('runs',type=Path,nargs='+')
    args = arg.parse_args()
    batches = {}
    for run in args.runs:
        batches[run.name] = {p.parent.name: read_case(p.parent) for p in sorted(run.glob('*/trace.json'))}
    # One record per interaction (the raw cast PNGs and input logs stay separate).
    args.output.write_text('{\n'+',\n'.join(f'  {json.dumps(key)}: {{\n'+',\n'.join(
        f'    {json.dumps(name)}: {json.dumps(row,separators=(",", ":"))}' for name,row in value.items())+
        '\n  }' for key,value in batches.items())+'\n}\n')


if __name__ == '__main__':
    main()
