#!/usr/bin/env python3
"""Read off-center board geometry and backdrop pixels from lossless Chrome frames."""
import argparse
from hashlib import sha256
import importlib.util
import json
from math import sqrt
from pathlib import Path
from statistics import median

ROOT = Path(__file__).resolve().parents[3]
SPEC = importlib.util.spec_from_file_location('pixels', ROOT/'scripts/r5-inspector/inspect-pixels.py')
PIXELS = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PIXELS)
CACHE = {}
MARKER = {'A': (58,80,0), 'B': (362,195,458)}


def measure(path, size):
    key = sha256(path.read_bytes()).hexdigest(),tuple(size)
    if key not in CACHE:
        CACHE[key] = picture(path,*size[:2])
    return CACHE[key]


def picture(path, css_w, css_h):
    (w,h), point = PIXELS.png(path)
    dx,dy = css_w/w,css_h/h
    gray = lambda p: all(abs(v-204)<=2 for v in p)
    # Include the antialiased transition between the gray marker and
    # the white board in a vertical board span.
    bright = lambda p: min(p)>=198 and max(p)-min(p)<4
    px = lambda x,y: point(min(w-1,max(0,int(x/dx))),min(h-1,max(0,int(y/dy))))
    rail = [px(21,y) for y in (64,404)]
    chrome = 31<=min(rail[0])<=62 and max(rail[0])-min(rail[0])<=5
    backdrop = px(5,css_h-6)

    def span(center, limit, pred):
        lo,hi = center,center+1
        while lo>0 and pred(lo-1):
            lo -= 1
        while hi<limit and pred(hi):
            hi += 1
        return lo,hi

    # Pick plausible marker columns every 5 CSS pixels, then read the true
    # pixel edges on the candidate. No editor API or center-of-stage assumption.
    marks = {}
    for x in range(int((387 if chrome else 0)/dx),w,max(1,int(6/dx))):
        y = 0
        while y<h:
            if not gray(point(x,y)):
                y += max(1,int(4/dy))
                continue
            a,b = span(y,h,lambda v:gray(point(x,v)))
            y = b+1
            if (b-a)*dy < 10 or a==0 or b==h:
                continue
            cy = (a+b)//2
            l,r = span(x,w,lambda v:gray(point(v,cy)))
            if (r-l)*dx<9:
                continue
            marks.setdefault((a,b,l,r),x)

    candidates = []
    for (top,bottom,left,right),x in marks.items():
        marker_z = (bottom-top)*dy/120
        if marker_z<.08 or marker_z>3.7 or (right-left)*dx>220*marker_z+5:
            continue
        cy = (top+bottom)//2
        y0,y1 = span(cy,h,lambda v:bright(point(x,v)))
        if (y1-y0)*dy>420*marker_z+9 or y1-y0 < bottom-top+2:
            continue
        # A visible white pixel either side certifies the corresponding
        # marker edge. A dock or screen edge is not a board edge.
        left_known = left>0 and bright(point(left-1,cy))
        right_known = right<w and bright(point(right,cy))
        if abs((right-left)*dx-220*marker_z)<4:
            left_known = True
        for name,(ox,oy,doc_y) in MARKER.items():
            z = marker_z
            estimated_y = top*dy - oy*z
            expected = [max(0,estimated_y), min(css_h,estimated_y+420*z)]
            error = abs(y0*dy-expected[0])+abs(y1*dy-expected[1])
            if error > max(8,4*dy):
                continue
            # Prefer a full white-board vertical span over the noisier ink
            # height when it is not cut by the compositor viewport.
            if y0>0 and y1<h:
                z = (y1-y0)*dy/420
                estimated_y = y0*dy
            mx = left*dx if left_known else right*dx-220*z if right_known else None
            bx = mx-ox*z if mx is not None else None
            if bx is not None and not (-640*z<=bx<=css_w):
                continue
            candidates.append((error-((right-left)*dx)/10000,name, bx, estimated_y,z,[left*dx,top*dy,right*dx,bottom*dy],doc_y))
    boards = {}
    for _,name,x,y,z,marker,doc_y in sorted(candidates,key=lambda c:c[0]):
        if name in boards:
            continue
        # Sample the sibling under the common plane and outside its marker.
        other_y = y + (458-2*doc_y)*z
        ob = [(round(x+320*z,3),round(other_y+38*z,3)),(round(x+160*z,3),round(other_y+200*z,3))] if x is not None else []
        sibling = [{'at':[sx,sy],'rgb':px(sx,sy)} for sx,sy in ob if 0<=sx<css_w and 0<=sy<css_h]
        boards[name] = {'x':round(x,3) if x is not None else None,'y':round(y,3),'scale':round(z,6),
                        'size':[round(640*z,3),round(420*z,3)],'marker':[round(v,3) for v in marker],
                        'siblingSamples':sibling}
    return {'css': [css_w,css_h], 'sampling':[round(dx,3),round(dy,3)],
            'leftRailRgb':rail, 'editorRail':chrome, 'backdrop':backdrop, 'boards':boards}


def read(p):
    return json.loads(p.read_text())


def run(path):
    result = {}
    for file in sorted(path.glob('*/trace.json')):
        label = file.parent.name
        trace = read(file)
        ev = [e for e in trace['events'] if e['trusted'] and e['type'] in ('click','keydown','mouseup')]
        if not ev:
            continue
        t0 = ev[0]['timestamp']
        size = trace['before']['viewport']
        cast = []
        for frame in trace['screencast']:
            if frame.get('timestamp') is None:
                continue
            dims = [frame.get('deviceWidth',size[0]),frame.get('deviceHeight',size[1]),size[-1]]
            at = frame['timestamp']*1000 - trace['origin'] - t0
            cast.append({'png':frame['path'],'at':round(at,3),'sample':measure(file.parent/frame['path'],dims)})
        shot = path/f'{label}.png'
        gap = [b['at']-a['at'] for a,b in zip(cast,cast[1:])]
        result[label] = {'events':ev,'view':[size,trace['after']['viewport']],
                         'focus':[trace['before']['focus'],trace['after']['focus']],
                         'gapMs':[round(median(gap),3),round(max(gap),3)] if gap else None,'frames':cast,
                         'stable':measure(shot,trace['after']['viewport']) if shot.is_file() else None}
    return result


def fit(all_runs):
    out = {}
    for kind in ('entry','escape'):
        trials = []
        for name,cases in all_runs.items():
            if not name.startswith('pen-'):
                continue
            for i in range(2,4):
                sequence = cases[f'{kind}-{i}']
                stage = cases[f'entry-{i}']['stable']['boards']
                if len(stage)!=1:
                    continue
                active = next(iter(stage))
                editor = (cases[f'escape-{i-1}'] if kind=='entry' else sequence)['stable']['boards'].get(active)
                if not editor:
                    continue
                a,b = (editor,stage[active]) if kind=='entry' else (stage[active],editor)
                if abs(b['scale']-a['scale'])<.08:
                    continue
                series = []
                for f in sequence['frames']:
                    pose = f['sample']['boards'].get(active)
                    if pose and 0<=f['at']<=550:
                        delta = (pose['scale']-a['scale'])/(b['scale']-a['scale'])
                        if -.10<delta<1.10:
                            series.append([f['at'],round(delta,5)])
                if len(series)>=6:
                    trials.append({'run':name,'case':f'{kind}-{i}','board':active,'start':a,'end':b,'points':series})
        if not trials:
            continue
        choices = []
        for power in (1,2,3,4,5):
            def loss(duration,delay):
                def err(t,y):
                    x = min(1,max(0,(t-delay)/duration))
                    return (1-(1-x)**power-y)**2
                return sum(sum(err(t,y) for t,y in s['points'])/len(s['points']) for s in trials)/len(trials)
            error,dur,delay = min((loss(d,l),d,l) for d in range(160,651,5) for l in range(0,41,4))
            choices.append({'power':power,'durationMs':dur,'offsetMs':delay,'rmse':round(sqrt(error),6)})
        out[kind] = {'trials':trials,'fit':choices}
    return out


def main():
    opts = argparse.ArgumentParser(description=__doc__)
    opts.add_argument('output',type=Path)
    opts.add_argument('runs',type=Path,nargs='+')
    args = opts.parse_args()
    runs = {p.name:run(p) for p in args.runs}
    payloads = {n:'{\n'+',\n'.join(f'    {json.dumps(k)}: {json.dumps(v,separators=(",",":"))}' for k,v in cases.items())+'\n  }' for n,cases in runs.items()}
    payloads['fits'] = json.dumps(fit(runs),separators=(',',':'))
    args.output.write_text('{\n'+',\n'.join(f'  {json.dumps(n)}: {value}' for n,value in payloads.items())+'\n}\n')


if __name__=='__main__':
    main()
