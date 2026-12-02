#!/usr/bin/env python3
"""Check the R37 replay receipts and emit a compact, recomputable summary."""
import argparse
from hashlib import sha256
import importlib.util
import json
from pathlib import Path
from measure import PIXELS


def read(path):
    return json.loads(path.read_text())


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def bridge(path, fixed):
    phases = {}
    for capture in sorted(path.glob('*.bridge.json')):
        observed = read(capture)
        submits = observed['submits']
        stamps = [s['raf']['time'] for s in submits if s['raf'] is not None]
        outside = len(submits) - len(stamps)
        duplicates = len(stamps) - len(set(stamps))
        if fixed:
            assert outside == duplicates == 0, capture
        name = observed['label']
        idle = 'idle' in name
        assert bool(submits) != idle, capture
        events = [e['time'] for e in observed['events'] if e['trusted']]
        start = events[0] if events else None
        first = round(submits[0]['begin'] - start, 2) if submits and start is not None else None
        last = round(submits[-1]['end'] - start, 2) if submits and start is not None else None
        phases[name] = {'rAF': len(observed['raf']), 'submits': len(submits), 'outside': outside,
                        'duplicate': duplicates, 'firstBeginMs': first, 'lastEndMs': last}
    assert phases, path
    return phases


def intermediate(case, stage_z, rail):
    return [f for f in case['frames'] if 0 <= f['at'] <= 500
            and f['sample']['editorRail'] == rail and any(
                1.015 < pose['scale'] < stage_z - .012 for pose in f['sample']['boards'].values())]


def editor_plane(path, css, selected=False):
    """Board A edges in the space between the product editor side panels.

    The selected marker is outlined in blue and partly behind the inspector
    at the narrow size. Use the white plane and the A–B dark gap instead.
    """
    (w, h), pixel = PIXELS.png(path)
    dx, dy = css[0]/w, css[1]/h
    x = int(490/dx)
    rgb = lambda y: pixel(x,y)
    white = lambda y: min(rgb(y)) >= 195
    background = lambda y: all(abs(v-c) <= 2 for v,c in zip(rgb(y), (24,24,27)))
    top = next((y for y in range(int(52/dy), int(215/dy)) if white(y)),None)
    if top is None:
        return None
    for lo in range(int(450/dy), h-4):
        if not background(lo) or not white(lo-2):
            continue
        hi = lo
        while hi < h and background(hi):
            hi += 1
        if 32 <= (hi-lo)*dy <= 78 and hi+2 < h and white(hi+2):
            if not 405 <= (lo-top)*dy <= 810:
                continue
            scale = (lo-top)*dy/420
            pose = {'xProbe':round(x*dx, 3), 'topY':round(top*dy, 3), 'bottomY':round(lo*dy, 3),
                    'scale':round(scale, 6), 'nextBoardY':round(hi*dy, 3)}
            if selected:
                marker_y = int(top + 148*scale/dy)
                marker_x = next(xx for xx in range(int(410/dx),x)
                                if all(abs(v-204)<=2 for v in pixel(xx,marker_y)))
                pose['leftX'] = round(marker_x*dx-58*scale, 3)
            return pose
    return None


def prototype_rows(raw):
    path = Path(__file__).resolve().parent.parent/'r15-play-frame-owner/compare.py'
    spec = importlib.util.spec_from_file_location('r15_compare', path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    source = raw/'r15-play'
    assert read(source/'passed.json')['repeats'] == 3
    rows = []
    for n in range(1,4):
        for phase in module.PHASES:
            row, duplicates = module.row(source,n,phase,None)
            assert not duplicates and row['outsideRaf']==0, phase
            assert bool(row['submits']) == (phase!='closed-idle'), phase
            rows.append(row)
    return rows


def attribution(raw):
    source = raw/'baseline-attribution/entry-1.bridge.json'
    if not source.exists():
        return None
    trace = read(source)
    table = raw/'site-named/r15-symbols.json'
    build = read(raw/'baseline-attribution/environment.json')['probe']
    assert build['symbolsSha256'] == digest(table) and build['variant']=='release-with-names'
    symbols = read(table)
    return {'namedWasm':build['engineWasmSha256'], 'stockWasm':build['stockWasmSha256'],
            'sameExecutableSections':build['sameExecutableSectionsAsStock'], 'submits':[
                {'begin':s['begin'],'rAF':s['raf'], 'stack':[[idx,pc,symbols.get(str(idx))]
                    for idx,pc in trace['stacks'][s['stack']]]} for s in trace['submits']]}


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument('raw', type=Path)
    cli.add_argument('geometry', type=Path)
    cli.add_argument('out', type=Path)
    args = cli.parse_args()
    raw, all_geo = args.raw, read(args.geometry)
    lanes = ['web-before-wide', 'web-before-narrow', 'web-before-reduce',
             'web-after-wide', 'web-after-narrow', 'web-after-reduce-wide', 'web-after-reduce-narrow']
    checks = {}
    for lane in lanes:
        fixed, reduced = '-after-' in lane, 'reduce' in lane
        path = raw/lane
        phases = bridge(path, fixed)
        receipt = read(path/'receipt.json')
        assert receipt['beforeVersion'] == receipt['afterPlayVersion'], lane
        assert receipt['nudgeVersion'] < receipt['undoVersion'] <= receipt['finalVersion'], lane
        result = {'receipt': receipt, 'bridge': phases}
        if fixed and reduced:
            width = lane.split('-')[-1]
            generic = raw/f'web-after-{width}'
            for case in ('entry-1', 'escape-1'):
                assert digest(path/f'{case}.png') == digest(generic/f'{case}.png'), (lane, case)
            capture = all_geo[lane]['entry-1']
            terminal = capture['stable']['boards']['A']['scale']
            visible_stages = [f for f in capture['frames'] if f['at'] >= 0 and 'A' in f['sample']['boards']]
            assert visible_stages, lane
            assert all(not f['sample']['editorRail'] and abs(f['sample']['boards']['A']['scale']-terminal)<.012
                       for f in visible_stages), lane
            result['firstVisibleStage'] = visible_stages[0]
        if fixed and not reduced:
            width = lane.split('-')[-1]
            geo = all_geo[lane]
            before = raw/f'web-before-{width}'
            for case in ['editor-original', 'entry-1', 'escape-1', 'actual', 'resize-exit']:
                assert digest(before/f'{case}.png') == digest(path/f'{case}.png'), (lane, case)
            assert digest(path/'rail-return.png') == digest(path/'rail-undo.png')
            assert receipt['returned']['actualSize']['label'] == 'Canvas'
            assert receipt['returned']['railEditableBoard'] == ('r27-board-a' if width=='wide' else 'r27-board-b')
            stage = geo['entry-2']['stable']['boards']['A']
            assert abs(stage['x'] - 40) < 1 and abs(stage['size'][0] - (1218 if width=='wide' else 740)) < 2
            context = [f for f in intermediate(geo['entry-2'], stage['scale'], False)
                       if any(44 < rgb['rgb'][0] < 240 for pose in f['sample']['boards'].values()
                              for rgb in pose['siblingSamples'])]
            assert context, (lane, 'entry camera and dimmable sibling')
            case = geo['escape-2']
            stable_editor = editor_plane(path/'editor-original.png', case['view'][1], selected=True)
            assert stable_editor and abs(stable_editor['scale']-1) < .006
            editor = []
            for f in case['frames']:
                if not (0 <= f['at'] <= 240 and f['sample']['editorRail']):
                    continue
                plane = editor_plane(path/'escape-2'/f['png'], case['view'][1])
                if plane and 1.015 < plane['scale'] < stage['scale']-.012:
                    editor.append({'at':f['at'], 'png':f['png'], **plane})
                if len(editor)==2:
                    break
            assert len(editor)==2 and editor[0]['bottomY'] > editor[1]['bottomY'], (lane, 'moving under editor chrome')
            assert geo['resize-entry']['view'][0] == geo['resize-exit']['view'][1]
            assert geo['resize-entry']['view'][1] == geo['resize-exit']['view'][0]
            resized_stage = geo['resize-entry']['stable']['boards']['A']
            assert (resized_stage['size'][0] < stage['size'][0]) == (width=='wide')
            interrupt = {}
            for delay in (65, 155):
                case = geo[f'interrupt-{delay}']
                enter, esc = (e['timestamp'] for e in case['events'] if e['key'] in ('Enter', 'Escape'))
                assert 0 < esc - enter < 445
                assert case['stable']['editorRail']
                assert digest(path/f'interrupt-{delay}.png') == digest(path/'editor-original.png')
                interrupt[delay] = round(esc-enter, 3)
            result['geometry'] = {'stage': stage, 'resizedStage': resized_stage,
                                  'entryDimSample': context[0], 'liveReturnSamples': editor,
                                  'stableEditorPlane': stable_editor,
                                  'stableMatchesBaseline': True, 'railUndoMatches': True,
                                  'interruptActualMs': interrupt}
        checks[lane] = result

    pen = {}
    for kind, bounds in [('entry', .025), ('escape', .045)]:
        measured = all_geo['fits'][kind]
        assert len(measured['trials']) == 4, kind
        quartic = next(c for c in measured['fit'] if c['power'] == 4)
        assert quartic['rmse'] < bounds, kind
        pen[kind] = {'candidates': measured['fit'], 'points': [len(t['points']) for t in measured['trials']]}
    for size in ('wide', 'narrow'):
        root = raw/f'pen-{size}'
        check = read(root/'editable.json')
        assert check['before'] != check['nudged'] and check['before'] == check['undone']
        assert read(root/'complete.json')['offline']
        assert all_geo[f'pen-{size}']['return-other']['focus'][-1]['tag'] == 'BODY'

    source = read(raw/'save/complete.json')
    reopened = read(raw/'reopen/complete.json')
    assert source['savedHash'] == reopened['retainedFileHash'] != source['originalSourceHash']
    # One line per phase keeps the committed derived evidence compact.
    dump = lambda v: json.dumps(v,separators=(',',':'))
    expanded = lambda v: '{\n'+',\n'.join(f'    {dump(k)}: {dump(item)}' for k,item in v.items())+'\n  }'
    blocks = {'pen':expanded(pen), 'web':expanded(checks),'save':dump(source),'reopened':dump(reopened),
              'namedReducedBaseline':dump(attribution(raw)),
              'prototype':'[\n    '+',\n    '.join(map(dump,prototype_rows(raw)))+'\n  ]'}
    args.out.write_text('{\n'+',\n'.join(f'  {dump(k)}: {v}' for k,v in blocks.items())+'\n}\n')


if __name__ == '__main__':
    main()
