#!/usr/bin/env python3
"""Check independent browser pixels, trusted inputs and the bound-file receipts."""
import argparse
import hashlib
import json
from pathlib import Path

from measure import picture, pixels


CASE_ORDER = ('enter', 'mouse-previous-edge', 'mouse-next', 'key-right', 'key-right-edge',
              'key-left', 'key-left-edge', 'mouse-next-again', 'mouse-next-edge', 'actual-size',
              'right-at-actual-size', 'fit-again')
PEN_ORDER = ('enter', 'key-right', 'key-left', 'mouse-previous', 'mouse-next',
             'mouse-next-edge', 'mouse-previous-edge', 'actual-size',
             'right-at-actual-size', 'left-at-actual-size', 'fit-again')


def read(path):
    return json.loads(path.read_text())


def check_pictures(group, order, poses, actual=()):
    assert len(order) == len(poses)
    for case, pose in zip(order, poses):
        row = group[case]
        assert row['action']['trusted'] and row['viewport'] == [1298,1029,2] and row['zoom'] == 1, case
        stable = row['settledScreenshot']
        assert stable['size'] == [2596,2058] and stable['pose'] == pose, (case, stable, pose)
        target = 640 if case in actual else 1218
        assert abs(stable['widthCss']-target) <= 1, (case, stable)


def check_bound(root, name, source_hash):
    folder = root/name
    data = read(folder/'bound-receipt.json')
    assert data['originalSourceHash'] == source_hash
    assert data['before'] == data['afterPlay']
    assert data['afterPlayHash'] == data['originalDiskHash']
    assert data['editorReturned']['focus']['tag'] == 'BODY'
    assert data['edited']['document']['pages'][0]['children'][0]['children'][0]['x'] == 59
    assert data['undone']['document']['pages'] == data['before']['document']['pages']
    assert data['saved']['document']['pages'] == data['before']['document']['pages']
    assert data['saved']['mtimeMs'] > data['beforeSave']
    assert data['saved']['document']['editorMeta']['scenario'] == 'slides'
    save = read(folder/'save/trace.json')
    assert any(e['trusted'] and e['type']=='click' for e in save['events'])
    focused = read(folder/'exit-with-toolbar-focus/trace.json')
    escape = next(e for e in focused['events'] if e.get('key')=='Escape' and e['type']=='keydown')
    assert escape['trusted'] and escape['focus']['label']=='Exit presentation'
    assert focused['after']['focus']['label']=='Canvas'
    # Probe the selected canvas rectangle, outside the sidebar and inspector.
    # Compare the actual two physical-pixel movement at unchanged 100% editor zoom.
    def marker_span(tag):
        (w,h), point = pixels.png(folder/(tag+'.png'))
        assert (w,h) == (2596,2058)
        line = [x for x in range(435*2,690*2) if point(x,180*2) == (204,204,204)]
        assert len(line) > 400, (name, tag)
        return line[0], line[-1]
    initial, returned, edited, undone = map(marker_span,
        ('editor-before','escape-return','editor-nudge','editor-undo'))
    assert initial == returned == undone, (name, initial, returned, undone)
    assert tuple(v+2 for v in returned) == edited, (name, returned, edited)
    return data


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('root',type=Path)
    parser.add_argument('geometry',type=Path)
    args = parser.parse_args()
    source = Path(__file__).with_name('two-slides.op')
    source_hash = hashlib.sha256(source.read_bytes()).hexdigest()
    combined = read(args.geometry)
    pen, before, after = (combined[x] for x in ('pen-reference','web-before-final','web-after'))
    check_pictures(pen,PEN_ORDER,'BABABABBABB',
                   ('actual-size','right-at-actual-size','left-at-actual-size'))
    check_pictures(before,CASE_ORDER,'AABBBAABBBBB',('actual-size','right-at-actual-size'))
    check_pictures(after,CASE_ORDER,'ABABABABAABB',('actual-size','right-at-actual-size'))
    for edge in ('enter','key-right','key-left','mouse-next-edge','mouse-previous-edge'):
        assert ['Previous slide',False] in pen[edge]['controlsAfter']
        assert ['Next slide',False] in pen[edge]['controlsAfter']
    assert ['Previous slide',True] in before['enter']['controlsAfter']
    assert ['Next slide',True] in before['key-right']['controlsAfter']
    assert ['Previous slide',False] in after['enter']['controlsAfter']
    assert ['Next slide',False] in after['key-right']['controlsAfter']
    assert pen['escape-return']['focus'][-1]['tag'] == 'BODY'
    edits = read(args.root/'pen-reference/return-edit-undo.json')
    initial, edited, undone = (edits[x]['inspector'] for x in ('before','nudged','undone'))
    assert initial == undone and len(initial) > 3 and int(edited[1])-int(initial[1]) == 1

    check_bound(args.root,'web-before-final',source_hash)
    verified = check_bound(args.root,'web-after',source_hash)
    reopened = read(args.root/'web-reopened/complete.json')
    assert reopened['retainedFileHash'] == verified['saved']['sha256']
    assert reopened['originalSourceHash'] == source_hash and reopened['activePage'] == 0
    for label,pose,width in (('slide-a-fit','A',1218),('slide-b-fit','B',1218),
                             ('slide-a-actual','A',640),('slide-b-actual','B',640)):
        frame = picture(args.root/'native'/(label+'.png'))
        assert frame['size'] == [2596,2058] and frame['pose'] == pose and abs(frame['widthCss']-width) <= 1
    print('Verified public Pen and before/after Chrome pixels, actual Save/reopen and both native Skia slides.')


if __name__ == '__main__':
    main()
