#!/usr/bin/env python3
"""Verify endpoints, interruptions, scheduling and editor restoration from evidence."""
import argparse
import json
from pathlib import Path
from statistics import median

from measure import PIXELS


def read(p):
    return json.loads(p.read_text())


def between(leg):
    return [r for r in leg['frames'] if r['box'] and r['afterInput'] is not None and r['afterInput'] >= 0]


def board(legs, name, slide, scale):
    box = legs[name]['settled']
    assert box and box['slide']==slide and abs(box['scale']-scale)<.002, (name,box,slide,scale)
    return box


def editor_pixels(run):
    # This crop contains the editable rectangle's top and left edges, well
    # inside the editor canvas at both widths, not the Slides thumbnail.
    cut = (420, 115, 570, 240)
    states = ['editor-before','cancel-escape','editor-nudge','editor-undo']
    rows = []
    for label in states:
        _, sample = PIXELS.png(run/f'{label}.png')
        rows.append([sample(x*2,y*2) for y in range(cut[1],cut[3]) for x in range(cut[0],cut[2])])
    assert rows[0]==rows[1]==rows[3] and rows[2]!=rows[0], (run,'editor crop, Esc or Undo')
    assert sum(color==(204,204,204) for color in rows[0])>5000, (run,'editor crop not on node')
    return {'states':states, 'cssCrop':cut, 'sampling':'One RGB sample per CSS px, full viewport at DPR 2',
            'pixels':len(rows[0]),'changedByNudge':sum(a!=b for a,b in zip(rows[0],rows[2]))}


def bridge_receipts(run):
    result = {}
    for file in sorted(run.glob('*.bridge.json')):
        trace = read(file)
        frames = trace['submits']
        name = trace['label']
        in_raf = [f for f in frames if f['raf']]
        if name!='enter':
            assert len(in_raf)==len(frames), (file,'outside-rAF submission')
        assert len({f['raf']['time'] for f in in_raf}) == len(in_raf), (file,'multiple submissions in one rAF')
        if 'idle' in name:
            assert len(frames)==0, file
        action = next((e['time'] for e in trace['events'] if e['type'] in ('mouseup','keydown') and e['trusted']),None)
        input_after = [f for f in frames if action is not None and f['begin']>=action]
        result[name] = {'observerRaf':len(trace['raf']), 'submits':len(frames), 'uniqueSubmitRaf':len(in_raf),
                        'outsideRaf':len(frames)-len(in_raf),
                        'afterInput':len(input_after), 'firstLastSubmitEndMs':
                        [round(input_after[i]['end']-action,3) for i in (0,-1)] if input_after else None}
    assert result['closed-idle']['submits']==0 and result['play-idle-start']['submits']==0
    return result


def verify_product(root, cases, size, page_cut=False):
    fit = ((1298 if size=='wide' else 820)-80)/640
    new_fit = ((820 if size=='wide' else 1298)-80)/640
    before, after, reduce = (cases[key+size] for key in ('web-before-','web-after-','web-reduce-'))
    for index in range(1,4):
        for direction, target in [('actual',1),('fit',fit)]:
            name = f'{direction}-{index}'
            a,b,c = [board(legs,name,'A',target) for legs in (before,after,reduce)]
            assert a==b==c, (size,name,a,b,c)
            assert before[name]['motion']['intermediate']==0
            assert reduce[name]['motion']['intermediate']==0
            assert after[name]['motion']['intermediate']>=4
            assert max(after[name]['motion']['maxOffsetFromCenter'])<=2, (size,name,'lost center')
    for name, slide, scale in [('keyboard-one','A',1),('keyboard-zero','A',fit),('keyboard-focus','A',1),
                               ('rapid-toggle','A',1),('left-wrap','B',1),('right-wrap','A',1),('end','B',1),
                               ('stage-tap-at-end','B',1),('swipe-back','A',1),('end-again','B',1),('home','A',1),
                               ('page-midzoom','B',fit),('resize-midzoom','B',1),('live-reduce','B',fit),('reenter','A',fit)]:
        assert board(before,name,slide,scale)==board(after,name,slide,scale), (size,name,'steady board changed')
    turns = between(after['rapid-toggle'])
    scales = [r['box']['scale'] for r in turns]
    assert 1.02<max(scales)<fit-.01 and abs(scales[-1]-1)<.006, (size,'interrupt hit stale endpoints',scales)
    peak = scales.index(max(scales))
    assert peak>1 and any(1+.008<r<max(scales)-.008 for r in scales[peak+1:]), (size,'no measured reversal')
    page = between(after['page-midzoom'])
    a_last = [r for r in page if r['box']['slide']=='A'][-1]
    incoming = [r for r in page if r['box']['slide']=='B']
    b_first = incoming[0]
    assert 1.02<a_last['box']['scale']<fit-.012, (size,a_last)
    if page_cut:
        assert all(abs(r['box']['scale']-fit)<.009 for r in incoming), (size,b_first)
    else:
        assert 1.02<b_first['box']['scale']<fit-.012, (size,b_first)
    resized = between(after['resize-midzoom'])
    new_center = [410,450] if size=='wide' else [649,514.5]
    reprojected = [r for r in resized if all(abs(a-b)<=2 for a,b in zip(r['box']['center'],new_center))]
    assert any(1.008<r['box']['scale']<new_fit-.012 for r in reprojected), (size,'no intermediate after actual resize')
    animated_run = root/f'web-after-{size}'
    media = read(animated_run/'live-media.json')
    assert [e['reduced'] for e in media]==[True,False]
    assert all(e['trusted'] for e in media)
    reduced_leg = between(after['live-reduce'])
    assert any(1.02<r['box']['scale']<fit-.018 for r in reduced_leg if r['at']<media[0]['at'])
    completed = [r for r in reduced_leg if r['at']>=media[0]['at'] and abs(r['box']['scale']-fit)<.005]
    assert completed and completed[0]['at']<media[1]['at'], (size,'not settled during reduced motion')
    assert all(abs(r['box']['scale']-fit)<.005 for r in reduced_leg if r['at']>=media[1]['at'])
    no_resume = read(animated_run/'live-reduce.bridge.json')
    assert not any(f['begin']>media[1]['at'] for f in no_resume['submits'])
    for key in ('web-before-','web-after-','web-reduce-'):
        run = root/(key+size)
        receipts = read(run/'file-and-focus.json')
        assert receipts['versions'][0]==receipts['versions'][1] and receipts['positions']==[58,59,58] and not receipts['activePage']
        if key!='web-reduce-':
            assert receipts['returnedFocus']['label']=='Canvas'
    levels = {key:bridge_receipts(root/(key+size)) for key in ('web-before-','web-after-','web-reduce-')}
    for name in ('actual', 'fit'):
        for i in range(1,4):
            key = f'{name}-{i}'
            assert levels['web-after-'][key]['afterInput']>=4
            assert 0<levels['web-reduce-'][key]['afterInput']<=2
    return {'bridge':levels,'editorPixels':editor_pixels(animated_run),'rapidPeakScale':max(scales),
            'pageChangeScale':[a_last['box']['scale'],b_first['box']['scale']],
            'settledAfterReduceMs':round(completed[0]['at']-media[0]['at'],3)}


def pen_receipts(cases):
    result = {}
    for size,repeats,flag in [(s,n,f) for s in ('wide','narrow') for n,f in ((5,'motion'),(3,'reduce'))]:
        run = f'pen-{size}-{flag}'
        current = cases[run]
        reply = {}
        for direction in ('actual','fit'):
            legs = [current[f'{direction}-{i}'] for i in range(1,repeats+1)]
            stats = [leg['motion'] for leg in legs]
            assert all(leg['reduced']==(flag=='reduce') for leg in legs)
            assert all(row['intermediate']>=4 and max(row['maxOffsetFromCenter'])<=2 for row in stats), (size,flag,stats)
            reply[direction] = {'intermediateCounts':[r['intermediate'] for r in stats],
                                'medianFirstMotionMs':round(median(r['firstAndLastIntermediateMs'][0] for r in stats),3),
                                'medianLastUsefulMs':round(median(r['firstAndLastIntermediateMs'][1] for r in stats),3),
                                'medianFirstNearTargetMs':round(median(r['firstNearTargetMs'] for r in stats),3),
                                'largestMotionGapMs':max(r['gapRangeDuringMotionMs'][1] for r in stats),
                                'largestCenterOffsetCss':[max(r['maxOffsetFromCenter'][d] for r in stats) for d in range(2)],
                                'fitLossSource':'fits'}
        result[run] = reply
    return result


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('raw',type=Path)
    p.add_argument('geometry',type=Path)
    p.add_argument('output',type=Path)
    p.add_argument('--page-cut', action='store_true', help='Expect the R87 incoming-board zoom policy')
    args = p.parse_args()
    cases = read(args.geometry)
    result = {'pen':pen_receipts(cases),'product':{s:verify_product(args.raw,cases,s,args.page_cut) for s in ('wide','narrow')}}
    groups = {key: '{\n'+',\n'.join(f'    {json.dumps(name)}: {json.dumps(run,separators=(",",":"))}'
                                    for name,run in runs.items())+'\n  }' for key,runs in result.items()}
    args.output.write_text('{\n'+',\n'.join(f'  {json.dumps(key)}: {child}' for key,child in groups.items())+'\n}\n')
    print('Verified Pen evidence and both widths of baseline, animated and reduced CanvasKit playback.')


if __name__=='__main__':
    main()
