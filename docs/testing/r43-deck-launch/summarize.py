#!/usr/bin/env python3
"""Recompute the layout, input, return-edit and frame receipts from raw runs."""
import argparse
from concurrent.futures import ProcessPoolExecutor
import json
from pathlib import Path
import re

from pixels import inspect


def read(path):
    return json.loads(path.read_text())


def zoom(state):
    for c in state['controls']:
        text = c['text'] if c['label']=='Zoom level' else c['label'] or ''
        if re.fullmatch(r'\d+%',text):
            return int(text[:-1]) / 100
    return None


def selected(state):
    return [c['label'] for c in state['controls'] if c['role']=='treeitem' and c['selected']=='true']


def bridge(path):
    if not path.exists():
        return None
    trace = read(path)
    def counts(frames):
        times = [f['raf']['time'] for f in frames if f['raf']]
        return {'submits':len(frames), 'duplicates':len(times)-len(set(times)),
                'outsideRaf':len(frames)-len(times)}
    all_frames = trace['submits']
    label = trace['label']
    event = 'keydown'
    if label.endswith('-launch') and not label.startswith('key-'):
        event = 'mousedown' if label.startswith('top-') else 'mouseup'
    boundary = next((e['entry'] for e in trace['events'] if e['trusted'] and e['type']==event),None)
    frames = [f for f in all_frames if boundary is None or f['begin']>=boundary]
    out = {**counts(frames),'rAF':len(trace['raf']), 'delivery':boundary}
    if len(all_frames)!=len(frames):
        out['beforeDelivery'] = counts([f for f in all_frames if f['begin']<boundary])
    return out


def phase(base, name, editor):
    state = read(base/f'{name}.json')
    scale = zoom(state) if editor else None
    assert scale is not None or not editor, name
    geometry = inspect(base/f'{name}.png',state['viewport'][:2],scale)
    focus = state['focus']
    doc_fields = [f['value'] for f in state.get('fields',[])[:6]]
    result = {'geometry':geometry, 'zoomReading':scale, 'focus':focus and (focus['label'] or focus['tag']),
              'selectedTreeRows':selected(state), 'inspectorFields':doc_fields}
    info = base/name/'trace.json'
    if info.exists():
        trace = read(info)
        result['inputs'] = [{k:e[k] for k in ('type','timestamp','key','mod','target') if k in e}
            for e in trace['events'] if e['trusted'] and e['type'] in ('mousedown','keydown')]
        result['castFrames'] = len(trace['screencast'])
    return result


def lane(base):
    done = read(base/'complete.json')
    cases = {}
    pen = base.name.startswith('pen-')
    for p in sorted(base.glob('*-launch.json')):
        name = p.name.removesuffix('-launch.json')
        before = phase(base,name+'-before',True)
        launch = phase(base,name+'-launch',False)
        back = phase(base,name+'-return',True)
        item = {'before':before, 'launch':launch, 'return':back}
        assert len(launch['geometry'])==1 and launch['inputs'] and back['inputs'], (base,name)
        if (base/f'{name}-flip.json').exists():
            item['flip'] = phase(base,name+'-flip',False)
            assert len(item['flip']['geometry'])==1 and item['flip']['geometry'].keys()!=launch['geometry'].keys()
        if pen:
            edit = base/f'{name}-edit.json'
            if edit.exists():
                t = read(edit)
                old,new = ([f['value'] for f in t[key][:3]] for key in ('before','nudged'))
                assert old[0]==new[0] and int(new[1])==int(old[1])+1 and t['before']==t['undone'],edit
                item['edit'] = {'frame':old[0], 'x':[old[1],new[1],old[1]]}
            item['wheelCount'] = len(read(base/f'{name}-before.json')['wheels'])
        else:
            item['edit'] = done['ledger'][name]
            item['frames'] = {p:bridge(base/f'{name}-{p}.bridge.json')
                              for p in ('launch','return','deck-idle','editor-idle')}
            assert all(item['frames'][p]['submits']==0 for p in ('deck-idle','editor-idle'))
            if done['lane']!='before':
                assert all(not (f['outsideRaf'] or f['duplicates']) for f in item['frames'].values())
        cases[name] = item
    return {'receipt':done,'cases':cases}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output',type=Path)
    parser.add_argument('lanes',type=Path,nargs='+')
    parser.add_argument('--workers',type=int,default=1)
    opts = parser.parse_args()
    if opts.workers>1:
        with ProcessPoolExecutor(opts.workers) as pool:
            rows = dict(zip((p.name for p in opts.lanes), pool.map(lane,opts.lanes)))
    else:
        rows = {p.name:lane(p) for p in opts.lanes}
    dump = lambda data: json.dumps(data,separators=(',',':'))
    opts.output.write_text('{\n'+',\n'.join('  '+dump(name)+': {\n    "receipt": '+dump(row['receipt'])
        +',\n    "cases": {\n'+',\n'.join('      '+dump(k)+': '+dump(v) for k,v in row['cases'].items())
        +'\n    }\n  }' for name,row in rows.items())+'\n}\n')


if __name__=='__main__':
    main()
