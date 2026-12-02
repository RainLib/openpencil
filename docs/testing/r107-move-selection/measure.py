#!/usr/bin/env python3
"""Derive CSS geometry, overlay pixels and non-resampled A-aligned pairs from R107 PNGs."""
import argparse
from collections import Counter
from itertools import product
import json
from math import ceil, floor, sqrt
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw


def box_fmt(b):
    return [round(p,3) for p in b]


def rgb(p):
    return "#" + "".join(f"{n:02X}" for n in p[:3])


def svg_free_draw(img, label, loc):
    ImageDraw.Draw(img).text(loc,label,fill=(245,245,247),font_size=24)


def align_panel(im, anchor, dims, pad=14):
    x,y=anchor
    w,h=dims
    return im.crop((round((x-pad)*2), round((y-pad)*2),round((x-pad+w)*2),round((y-pad+h)*2)))


def pair(a, b, anchors, dims, labels, tag, out):
    panels = [align_panel(im,p,dims) for im,p in zip((a,b),anchors)]
    w,h=panels[0].size
    img=Image.new("RGB",(2*w+12,h+57),(45,45,48))
    for i, panel in enumerate(panels):
        x = i*(w+12)
        svg_free_draw(img, labels[i], [x+13,15])
        img.paste(panel,(x,53))
    file=out/f"{tag}.png"
    img.save(file,optimize=True)
    return file.name


def delta_plane(im, reference):
    diff=ImageChops.difference(im,reference)
    r,g,b=diff.split()
    diff=ImageChops.lighter(ImageChops.lighter(r,g),b)
    return diff.point(lambda n:255 if n>16 else 0)


def hist(samples, limit=5):
    return {rgb(c):n for c,n in Counter(samples).most_common(limit)}


def run_css(im, d, axis, through, span, scale=2):
    """Cross section centered on a predicted line, but sample a clear part of that edge."""
    s = lambda css: round(css*scale)
    start, end = map(s,span)
    if end - start < 10:
        return {"notMeasured":"not enough non-overlapping clear edge"}
    result=[]
    for step in range(s(through)-4,s(through)+5):
        ps=[(v,step) if axis=='h' else (step,v) for v in range(start,end)]
        colors=[im.getpixel(p) for p in ps if d.getpixel(p)]
        if colors:
            result.append({"offsetCss":round((step+.5)/scale-through,3),"coverage":round(len(colors)/len(ps),3),"colours":hist(colors,4)})
    return {"section":[axis,through,*span], "line":any(v["coverage"]>=.9 for v in result),
            "fullCoverageThicknessCss":sum(v["coverage"]>=.9 for v in result)/scale,"profile":result}


def infer_radius(mask):
    # Estimate the *outer raster* corner radius against a rounded-rect
    # silhouette. Counts at DPR 2 give an interval rather than a CSS token.
    w,h=mask.size
    patch=round(min(9*2,h/2,w/2))
    costs=[]
    for r_css in (n/4 for n in range(37)):
        r=r_css*2
        errors=0
        for x,y in product(range(patch),repeat=2):
            a,b=max(r-(x+.5),0),max(r-(y+.5),0)
            expected=a*a+b*b<=r*r
            errors+=expected!=bool(mask.getpixel((x,y)))
            errors+=expected!=bool(mask.getpixel((w-1-x,y)))
        costs.append((errors,r_css))
    best=min(q[0] for q in costs)
    candidates=[r for e,r in costs if e==best]
    return {"bestCssRange":[min(candidates),max(candidates)],"pixelsDisagree":best,"note":"outer raster fit, not source style token"}


def handle(im, d, pt, direction=(0,0)):
    x,y=pt
    center=(round(x*2),round(y*2));cx,cy=center
    white=lambda p:min(p)>=250
    if not white(im.getpixel(center)) or not d.getpixel(center):
        return {"pointCss":pt,"whiteCenter":False,"pixel":rgb(im.getpixel(center))}
    # Use uninterrupted changed stroke/border bands through the corner,
    # limited to a 10x10 CSS patch so outlines cannot dominate the handle size.
    votes=[]
    for xx,yy in product(range(cx-10,cx+10),range(cy-10,cy+10)):
        col=im.getpixel((xx,yy))
        if white(col): votes.append((xx,yy))
    assert votes
    xa,ya=min(p[0] for p in votes),min(p[1] for p in votes)
    xb,yb=max(p[0] for p in votes)+1,max(p[1] for p in votes)+1
    # Outermost corners (not the connected outline arms) distinguish
    # square corners from trimmed corners. Drive RGB modes from direct PNGs.
    corners=[(xa-2,ya-2),(xb+1,ya-2),(xa-2,yb+1),(xb+1,yb+1)]
    accent=[im.getpixel(p) for p in corners if d.getpixel(p)]
    zone=(xa-2,ya-2,xb+2,yb+2)
    all_px=[im.getpixel(p) for p in product(range(zone[0],zone[2]),range(zone[1],zone[3])) if d.getpixel(p)]
    solid=Counter([c for c in all_px if not white(c)]).most_common(1)
    # The center white 6 px is surrounded on each straight side by this band.
    ext=[]
    for axis,v0,v1,orth in [('x',xa,xb,cy+direction[1]*4),('y',ya,yb,cx+direction[0]*4)]:
        at=lambda q: (q,orth) if axis=='x' else (orth,q)
        vs=[]
        for step in [-1,1]:
            t,count=(v0-1 if step<0 else v1),0
            while count<3 and solid and im.getpixel(at(t))==solid[0][0]:
                count+=1;t+=step
            vs.append(count)
        ext.append(vs)
    exterior=((xb-xa+sum(ext[0]))/2,(yb-ya+sum(ext[1]))/2)
    return {"pointCss":pt,"whiteCenter":True,"whiteCoreCss":[(xb-xa)/2,(yb-ya)/2],
            "outerCssAcrossCoreAwayFromUnionLine":exterior,"solidColorCounts":hist(all_px),
            "outerCornerColorHits":len(accent),"outerCornerColors":hist(accent),
            "roundnessHint":"all four square extremes painted" if len(accent)==4 else "at least one square extreme not painted"}


def chip(im, d, union):
    l,t,r,b=union
    mx=(r+l)/2
    cr=(floor((mx-61)*2), floor((b+2)*2),ceil((mx+61)*2),ceil((b+33)*2))
    mask=d.crop(cr)
    pix=mask.getbbox()
    if not pix:
        return {"painted":False,"searchCss":[x/2 for x in cr]}
    x0,y0,x1,y1=pix
    absolute=x0+cr[0],y0+cr[1],x1+cr[0],y1+cr[1]
    silhouette=Image.new('L',(x1-x0,y1-y0))
    draw=ImageDraw.Draw(silhouette)
    for y in range(y0,y1):
        pts=[x for x in range(x0,x1) if mask.getpixel((x,y))]
        if pts:draw.line((min(pts)-x0,y-y0,max(pts)-x0,y-y0),fill=255)
    widths=[]
    for y in range(y0,min(y0+11,y1)):
        pts=[x for x in range(x0,x1) if mask.getpixel((x,y))]
        widths.append([y/2-y0/2, (min(pts)-x0)/2 if pts else None,(x1-1-max(pts))/2 if pts else None])
    inside=im.crop((absolute[0]+5,absolute[1]+5,absolute[2]-5,absolute[3]-5))
    all_inside=list(inside.get_flattened_data())
    rgb_counts=Counter(all_inside)
    midx=(absolute[0]+absolute[2])//2
    midy=(absolute[1]+absolute[3])//2
    shape_samples={"centerLeftInner":rgb(im.getpixel((absolute[0]+6,midy))),
                   "centerRightInner":rgb(im.getpixel((absolute[2]-7,midy))),
                   "topCenterRim":[rgb(im.getpixel((midx,y))) for y in range(absolute[1],absolute[1]+4)],
                   "topCenterInner":rgb(im.getpixel((midx,absolute[1]+5)))}
    nearWhite=sum(n for c,n in rgb_counts.items() if min(c)>=247)
    return {"painted":True,"outerBoxCss":[x/2 for x in absolute],"widthHeightCss":[(x1-x0)/2,(y1-y0)/2],
            "gapBelowUnionCss":absolute[1]/2-b,"centerErrorCss":round((absolute[0]+absolute[2])/4-mx,3),"cornerRadiusFit":infer_radius(silhouette),
            "topContourInsetCss":widths,"insideColorModes":hist(all_inside,8),"innerNearWhitePixels":nearWhite,"samples":shape_samples}


def inspect_overlay(im, reference, a, s, u):
    d=delta_plane(im,reference)
    l,t,r,b=u
    ax,ay,ar,ab=a
    sx,sy,sr,sb=s
    blank_outline={"unionTop":run_css(im,d,'h',t,(ar+8,r-8)),
                   "unionRight":run_css(im,d,'v',r,(t+8,sy-7)),
                   "unionBottom":run_css(im,d,'h',b,(l+8,sx-7)),
                   "unionLeft":run_css(im,d,'v',l,(ab+6,b-6))}
    individual_outline={"aRight":run_css(im,d,'v',ar,(ay+12,ab-9)),"aBottom":run_css(im,d,'h',ab,(ax+12,ar-9)),
                        "secondLeft":run_css(im,d,'v',sx,(sy+7,sb-6)),"secondTop":run_css(im,d,'h',sy,(sx+10,sr-10))}
    if 14<=sb-sy<=30:
        individual_outline['textBaselineInBottom3Css']=run_css(im,d,'h',sb-3,(sx+10,sr-10))
    corners={tag:handle(im,d,p,dr) for tag,p,dr in [('tl',[l,t],(-1,-1)),('tr',[r,t],(1,-1)),('br',[r,b],(1,1)),('bl',[l,b],(-1,1))]}
    mids={tag:handle(im,d,p) for tag,p in dict(top=[(l+r)/2,t], right=[r,(t+b)/2],bottom=[(l+r)/2,b],left=[l,(t+b)/2]).items()}
    return {"measuredUnionCssXYXY":u,"rectABoxCssXYXY":a,"secondBoxCssXYXY":s,
            "outline":blank_outline,"perNode":individual_outline,"corners":corners,"sideMidpoints":mids,"chip":chip(im,d,u)}


def xywh(obj):
    return [obj.get(k) for k in ('x','y','width','height')]


def ordered(rec, originals):
    keys=[o['id'] for o in originals]
    return sorted(rec['nodes'],key=lambda n:keys.index(n['id']))


def raw_short(obj):
    return {'xywh':xywh(obj),'type':obj['type'],'fontFamily':obj.get('fontFamily'),
            'fontSize':obj.get('fontSize'),'textGrowthAuthoredKey':obj.get('textGrowth')}


def gestures(ob):
    shapes=sorted(ob['authorBaseline']['nodes'],key=lambda n:n['x'])
    shrunk={}
    for tag,g in ob['gestures'].items():
        sel={k:v['count'] for k,v in g['outcomeSelection'].items()}
        after=ordered(g['authorAfter'],shapes)
        held=ob['shot'][g['held'].removesuffix('.png')]
        released=ob['shot'][g['released'].removesuffix('.png')]
        first,last=g['events']
        actual=[e for e in ob['trustedInputs'][first:last] if e['t'] in ('pointerdown','pointerup','keydown','keyup')]
        restored_visual=ob['shot'].get(g['undo'].get('image','').removesuffix('.png'))
        anchor=ob['calibration']['aBox'][:2]
        render_delta=[round(p-q,2) for p,q in zip(held['canvasInk']['rectangles'][0][:2],anchor)] if held['canvasInk']['rectangles'] else None
        shrunk[tag]={"cssFrom":g['from'],"cssTo":g['to'],"pointerDeltaCss":g['delta'],"trustedEventIndices":g['events'],'boundaryEvents':actual,
                     "tool":g['tool'],"shift":g['shift'],"changed":g['changed'],"selectionCount":sel,"authorAfter":[raw_short(o) for o in after],
                     "textAfter":g.get('textAfter'),"undoRestored":g['undo'].get('restored'),
                     "undoSelectionCount":restored_visual['selection']['count'] if restored_visual else None,
                     "authorDuringPointer":held.get('authorDuringPointer'),"baselineAOriginCss":anchor,"heldAOriginDeltaCss":render_delta,
                     "heldCanvasInk":held['canvasInk'],"releasedCanvasInk":released['canvasInk'],
                     "handleHover":g['beforeCur'],"heldCursor":held['cursor'],"releasedCursor":released['cursor'],
                     "postReleaseVisibleShapeChangeOver3Css":g.get('visibleRectangleChangeOver3Css')}
    return {"before":[raw_short(o) for o in shapes],"autoTextBefore":ob.get('autoTextBefore'),"results":shrunk}


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('evidence',type=Path)
    root=p.parse_args().evidence.resolve()
    pairs=root/'pairs'
    pairs.mkdir(exist_ok=True)
    summary={}
    for lane,fixture in product(('narrow','wide'),('rectangles','mixed')):
        paths=[root/e/lane/fixture for e in ('pen','op')]
        raws=[json.loads((folder/'observations.json').read_text()) for folder in paths]
        assert all(r['eventsSummary']['allTrusted'] and r['eventsSummary']['allPenInputOffline'] and not r.get('error') for r in raws)
        cal=[r['calibration'] for r in raws]
        loaded=lambda folder, tag: Image.open(folder/f'{tag}.png').convert('RGB')
        fact={"viewport":raws[0]['viewport'],"measurements":{},"pairs":[],"gestures":{},"cursorProbes":{}}
        engines=('pen','op')
        for e,r,f,c in zip(engines,raws,paths,cal):
            assert c['zoom']==100 and r['viewport']==fact['viewport']
            reference=loaded(f,'unselected-100')
            move=loaded(f,'move-rest-100')
            scale=loaded(f,'scale-rest-100')
            args=(c['aBox'],c['secondBox'],c['union'])
            fact['measurements'][e]={'move':inspect_overlay(move,reference,*args),'scale':inspect_overlay(scale,reference,*args)}
            fact['gestures'][e]=gestures(r)
            fact['cursorProbes'][e]=r['cursorProbes']
        spanW=max(c['union'][2]-c['union'][0] for c in cal)
        spanH=max(c['union'][3]-c['union'][1] for c in cal)
        anchors=[c['aBox'][:2] for c in cal]
        tags=('move-rest-100','move-shift-off','move-shift-on','move-escape','move-corner-held','move-corner-released',
              'move-corner-shift-held','move-blank-held','move-blank-shift-held','move-edge-right-held','move-node-interior-held',
              'scale-rest-100','scale-corner-held')
        w,h,d=raws[0]['viewport']
        labels=(f'Pen  |  {w} x {h} CSS  |  DPR {d}', f'OpenPencil  |  {w} x {h} CSS  |  DPR {d}')
        for tag in tags:
            ims=[loaded(folder,tag) for folder in paths]
            fact['pairs'].append(pair(*ims,anchors,[ceil(spanW+97),ceil(spanH+78)],labels,f'{lane}-{fixture}-{tag}',pairs))
        if all('extraZoom' in r for r in raws):
            extras=[r['extraZoom'] for r in raws]
            ims=[]
            for e,r,f,c in zip(engines,raws,paths,extras):
                ims.append(loaded(f,'move-rest-200'))
                fact['measurements'][e]['move200']=inspect_overlay(ims[-1],loaded(f,'unselected-200'),c['aBox'],c['secondBox'],c['union'])
            fact['pairs'].append(pair(*ims,[c['aBox'][:2] for c in extras],[420,300],labels,f'{lane}-{fixture}-move-rest-200',pairs))
        summary[f'{lane}/{fixture}']=fact
    p=root/'measurements.json'
    p.write_text(json.dumps(summary,indent=2,ensure_ascii=False)+'\n')
    print(p)


if __name__=='__main__':
    main()
