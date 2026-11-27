#!/usr/bin/env python3
"""Read the white scratch boards from pixels, with no app camera state access."""
import importlib.util
import json
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[3]
SPEC = importlib.util.spec_from_file_location('png', ROOT/'scripts/r5-inspector/inspect-pixels.py')
PNG = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PNG)
BOARDS = {'A': (640,420), 'B': (600,300)}


def inspect(file, view, zoom=None):
    (w,h), pixel = PNG.png(Path(file))
    dx,dy = view[0]/w,view[1]/h
    white = lambda x,y: min(pixel(x,y))>=248

    def span(center, limit, predicate):
        lo,hi = center,center+1
        while lo>0 and predicate(lo-1):
            lo -= 1
        while hi<limit and predicate(hi):
            hi += 1
        return lo,hi

    def rect(left,top,right,bottom):
        return [round(left*dx,3),round(top*dy,3),round(right*dx,3),round(bottom*dy,3)]

    if zoom is None:
        x,y = w//2,h//2
        if not white(x,y):
            return {}
        l,r = span(x,w,lambda t:white(t,y))
        a,b = span(y,h,lambda t:white(x,t))
        ratio = (r-l)*dx/((b-a)*dy)
        board = next((name for name,(dw,dh) in BOARDS.items() if abs(dw/dh-ratio)<.015),None)
        return {board:{'rect':rect(l,a,r,b), 'zoom':round((r-l)*dx/BOARDS[board][0],6)}} if board else {}

    # Avoid thumbnails/status labels and inspect the unobscured canvas strip.
    # Zoom is the visible toolbar reading, rounded to the nearest percent.
    # When chrome clips a board's x edge, retain its visible span instead.
    result = {}
    for x in range(round(438/dx),round((view[0]-233)/dx),round(8/dx)):
        y = round(53/dy)
        while y < h-round(15/dy):
            if not white(x,y):
                y += max(1,round(2/dy))
                continue
            a,b = span(y,h,lambda t:white(x,t))
            y = b+1
            if a<round(51/dy) or b>=h-round(12/dy):
                continue
            width = next(((n,dw,dh) for n,(dw,dh) in BOARDS.items()
                          if abs((b-a)*dy-dh*zoom)<=max(2.7,dh*.006)),None)
            if not width:
                continue
            n,dw,dh = width
            mid = (a+b)//2
            l,r = span(x,w,lambda t:white(t,mid))
            if (r-l)*dx>dw*zoom+5:
                continue
            fitted = abs((r-l)*dx-dw*zoom)<=max(3.5,dw*.006)
            current = result.get(n)
            if current is None or current['stripsPx']<(r-l):
                result[n] = {'visibleRect':rect(l,a,r,b), 'fullLeft':round(l*dx,3) if fitted else None,
                             'zoom':round((b-a)*dy/dh,6),'stripsPx':r-l}
    return result


if __name__=='__main__':
    source,w,h,mode = sys.argv[1:]
    print(json.dumps(inspect(source,(int(w),int(h)),None if mode=='stage' else float(mode))))
