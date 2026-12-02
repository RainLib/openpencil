#!/usr/bin/env python3
"""Verify the observed launch/return matrix and preserved R15 frame owner."""
import importlib.util
import json
from pathlib import Path
import sys


def read(path):
    return json.loads(path.read_text())


def shown(step):
    return next(iter(step['geometry']))


def same_editor_bounds(trial, visible):
    start = trial['before']
    end = trial['return']
    assert start['geometry'].keys() == end['geometry'].keys() == {visible}
    assert start['zoomReading'] == end['zoomReading'] == 1
    for a,b in zip(start['geometry'][visible]['visibleRect'],end['geometry'][visible]['visibleRect']):
        assert abs(a-b)<=1, (start,end)


def prototype(raw):
    script = Path(__file__).resolve().parent.parent/'r15-play-frame-owner/compare.py'
    spec = importlib.util.spec_from_file_location('r15_compare',script)
    compare = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(compare)
    site = raw/'r15-play'
    assert read(site/'passed.json')['repeats']==3
    output = []
    for trial in range(1,4):
        for phase in compare.PHASES:
            row, dup = compare.row(site,trial,phase,None)
            assert not dup and not row['outsideRaf'], row
            assert bool(row['submits']) == (phase!='closed-idle'), row
            output.append(row)
    return output


def main():
    raw, data = map(Path,sys.argv[1:])
    rows = read(data)
    frame = {'A':'Frame 1', 'B':'Frame 2'}
    expected = {'rail-a-sees-b':('A','A'), 'key-a-sees-b':('A','A'), 'top-a-sees-b':('A','A'),
                'rail-b-sees-a':('B','B'), 'key-b-sees-a':('B','A'), 'rail-b-zoom-flip':('B','A'),
                'rail-none-sees-b':('B','B'), 'top-none-sees-b':('B','B'),'rail-neither':('B','B')}
    for size in ('wide','narrow'):
        pen = rows[f'pen-{size}']
        assert pen['receipt']['offline']
        for route in ('rail','top','key'):
            for selected,visible in [('A','B'),('B','A')]:
                case=pen['cases'][f'{route}-{selected.lower()}-sees-{visible.lower()}']
                assert case['before']['selectedTreeRows'] == [frame[selected]]
                assert shown(case['launch'])==selected
                assert case['return']['selectedTreeRows'] == [frame[selected]]
                assert case['return']['focus']=='BODY'
                same_editor_bounds(case,visible)
        for route in ('rail','top'):
            for control in ('none-sees-b','neither'):
                case=pen['cases'][f'{route}-{control}']
                assert case['before']['selectedTreeRows']==[]
                assert case['before']['geometry'].keys()==({'B'} if control=='none-sees-b' else set())
                assert shown(case['launch'])=='B'
                assert case['return']['selectedTreeRows']==[frame['B']]
                assert case['return']['zoomReading'] < case['before']['zoomReading']
        for name,start,end in [('rail-b-zoom-flip','B','A'),('top-a-flip','A','B')]:
            case=pen['cases'][name]
            assert (shown(case['launch']),shown(case['flip']))==(start,end)
            assert case['edit']['frame']==frame[end]
        assert pen['cases']['rail-a-sees-b']['edit']['frame']==frame['A']
        assert pen['cases']['key-b-sees-a']['edit']['frame']==frame['B']
        controls = rows[f'pen-controls-{size}']
        assert controls['receipt']['offline']
        for name,visible,previous in [('rail-none-sees-a-last-b','A','B'),('top-none-sees-b-last-a','B','A')]:
            prior=read(raw/f'pen-controls-{size}'/f'{name}-prior-selection.json')
            chosen=[c['label'] for c in prior['controls'] if c['role']=='treeitem' and c['selected']=='true']
            assert chosen==[frame[previous]]
            case=controls['cases'][name]
            assert case['before']['selectedTreeRows']==[] and case['before']['geometry'].keys()=={visible}
            assert shown(case['launch'])==visible
            assert case['return']['selectedTreeRows']==[frame[visible]]

        old=rows[f'web-before-{size}']['cases']
        new=rows[f'web-after-{size}']['cases']
        assert shown(old['rail-a-sees-b']['launch'])=='B'
        assert shown(old['rail-b-sees-a']['launch'])=='A'
        assert shown(old['top-none-sees-b']['launch'])=='A'
        assert old['rail-none-sees-b']['edit']['changed'] is None
        for name,(start,end) in expected.items():
            case=new[name]
            assert shown(case['launch'])==start, name
            assert case['edit']['changed']==f'r43-{end.lower()}', name
            if 'flip' in case:
                assert shown(case['flip'])==end
            if '-sees-' in name and 'none-' not in name and 'flip' not in case:
                same_editor_bounds(case,'B' if start=='A' else 'A')
            if 'none-' in name or name.endswith('neither') or 'flip' in case:
                assert case['return']['zoomReading']!=case['before']['zoomReading']
                assert end in case['return']['geometry'], name
            assert case['frames']['launch']['submits']>1 and case['frames']['return']['submits']>1
        assert new['rail-a-sees-b']['return']['focus']=='Canvas'
        reduced=rows[f'web-reduce-{size}']['cases']['rail-a-sees-b']
        assert shown(reduced['launch'])=='A' and reduced['edit']['changed']=='r43-a'
        assert reduced['launch']['geometry']==new['rail-a-sees-b']['launch']['geometry']
        same_editor_bounds(reduced,'B')
    saved=rows['web-after-narrow']['receipt']
    reopened=rows['reopened']['receipt']
    assert saved['finalHash']!=saved['sourceHash']
    assert saved['finalHash']==reopened['originalHash']==reopened['finalHash']
    assert showed_reopened(rows['reopened']['cases']['reopened'])
    rows=prototype(raw)
    print('PASS: anonymous Pen, changed launch/return, Reduce Motion, Save/reopen and three R15 replays')
    (raw/'r15-rows.json').write_text('[\n'+',\n'.join(json.dumps(r,separators=(',',':')) for r in rows)+'\n]\n')


def showed_reopened(case):
    return (shown(case['launch']),shown(case['flip']))==('A','B') and 'B' in case['return']['geometry']


if __name__=='__main__':
    main()
