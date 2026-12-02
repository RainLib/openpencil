#!/usr/bin/env python3
"""Trusted input/screenshot smoke in Orca, deliberately not a timing run."""
import argparse
import json
import shutil
import subprocess
import time
from pathlib import Path
from urllib.parse import urlparse


def orca(*args):
    reply = subprocess.check_output(['orca', *map(str, args), '--json'], timeout=25, text=True)
    result = json.loads(reply)
    if not result['ok']:
        raise RuntimeError(result)
    return result['result']


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument('origin')
    cli.add_argument('output', type=Path)
    args = cli.parse_args()
    assert urlparse(args.origin).hostname == '127.0.0.1'
    args.output.mkdir(parents=True, exist_ok=True)
    url = args.origin.rstrip('/') + '/?theme=dark&locale=en-US&case=orca'
    page = orca('tab', 'create', '--url', url)['browserPageId']

    def action(*params, guard=True):
        return orca(*params, '--page', page, *(['--expect-url', url] if guard else []))

    def evaluate(expression):
        return json.loads(action('eval', '--expression', expression)['result'])

    def screenshot(name):
        path = action('screenshot', guard=False)['path']
        shutil.copyfile(path, args.output / f'{name}.png')

    try:
        deadline = time.monotonic() + 30
        while not evaluate('!!window.r11?.ready'):
            if time.monotonic() > deadline:
                raise RuntimeError('CanvasKit mount timed out')
            time.sleep(0.2)
        action('viewport', '--width', 1298, '--height', 1029, '--scale', 2, guard=False)
        evaluate('(async()=>{await r11.load("glass-masks");return true})()')
        time.sleep(0.65)
        env = evaluate('r11.environment()')
        assert env['viewport'] == [1298, 1029, 2] and env['canvasKitGpu'], env
        screenshot('before')
        evaluate('r11.begin("orca interactive smoke only")')
        action('mouse', 'move', '--x', 735, '--y', 546)
        action('mouse', 'down', '--button', 'middle')
        for x, y in [(771, 553), (807, 561), (843, 568)]:
            action('mouse', 'move', '--x', x, '--y', y)
        action('mouse', 'up', '--button', 'middle')
        trace = evaluate('r11.end()')
        assert trace['draws'] and all(e['trusted'] for e in trace['inputs'])
        assert sum(e['type'] == 'mousemove' and e['buttons'] == 4 for e in trace['inputs']) == 3
        screenshot('after')
        (args.output / 'orca-smoke.json').write_text(json.dumps({'environment': env, 'smoke': trace}, indent=2) + '\n')
    finally:
        orca('tab', 'close', '--page', page)


if __name__ == '__main__':
    main()
