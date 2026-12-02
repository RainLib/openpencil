#!/usr/bin/env python3
"""Copy unchanged representative PNGs and identify their original frames."""
import argparse
import json
from pathlib import Path
import shutil


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('raw',type=Path)
    p.add_argument('geometry',type=Path)
    p.add_argument('output',type=Path)
    a = p.parse_args()
    cases = json.loads(a.geometry.read_text())
    a.output.mkdir(parents=True,exist_ok=True)
    copied = {}

    def copy(label, source, sample=None):
        shutil.copyfile(a.raw/source,a.output/label)
        copied[label] = {'source':str(source),'sample':sample}

    for side, size, run in [(surface,size,pattern.format(size)) for surface,pattern in
                             [('pen','pen-{}-motion'),('web','web-after-{}')] for size in ('wide','narrow')]:
        legs = cases[run]
        for kind, leg in [('fit','enter'),('100','actual-1')]:
            copy(f'{side}-{size}-{kind}.png',Path(run)/f'{leg}.png',legs[leg]['settled'])
        for kind, leg in [('to100','actual-1'),('tofit','fit-1')]:
            sample = min((row for row in legs[leg]['frames'] if row.get('afterInput') is not None
                          and row['afterInput']>=0 and 'progress' in row),
                         key=lambda row:abs(row['progress']-.5))
            copy(f'{side}-{size}-{kind}-mid.png',Path(run)/leg/sample['png'],sample)
    for leg, at in [('enter',92),('escape',100)]:
        run = 'pen-wide-motion'
        sample = min((r for r in cases[run][leg]['frames'] if r['afterInput'] is not None),
                     key=lambda row:abs(row['afterInput']-at))
        copy(f'pen-wide-{leg}-separate.png',Path(run)/leg/sample['png'],sample)
    reversal = 'reverse-on-a' if (a.raw/'native'/'reverse-on-a.png').is_file() else 'reverse-on-b'
    for sample in ['wide-in-flight','narrow-resized-in-flight',reversal,'narrow-fit-terminal']:
        copy(f'skia-{sample}.png',Path('native')/f'{sample}.png')
    copy('web-editor-returned.png',Path('web-after-wide/cancel-escape.png'))
    lines = ',\n'.join(f'  {json.dumps(label)}: {json.dumps(record,separators=(",",":"))}'
                       for label,record in copied.items())
    (a.output/'shots.json').write_text('{\n'+lines+'\n}\n')


if __name__=='__main__':
    main()
