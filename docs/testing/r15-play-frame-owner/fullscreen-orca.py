#!/usr/bin/env python3
"""Exercise real presentation fullscreen in an owned Orca tab (not timing)."""
import argparse
import json
import shutil
import subprocess
import time
from pathlib import Path
from urllib.parse import urlsplit


def orca(*params):
    run = subprocess.run(['orca', *map(str, params), '--json'],
                         capture_output=True, check=False, text=True, timeout=25)
    reply = json.loads(run.stdout)
    if not reply['ok']:
        raise RuntimeError(reply)
    return reply['result']


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument('origin')
    cli.add_argument('output', type=Path)
    opts = cli.parse_args()
    base = urlsplit(opts.origin)
    assert base.scheme == 'http' and base.hostname == '127.0.0.1'
    location = opts.origin.rstrip('/') + '/?theme=dark&locale=en-US&case=r15-fullscreen'
    opts.output.mkdir(parents=True)
    page = orca('tab', 'create', '--url', location)['browserPageId']

    def action(*tail, guard=True):
        return orca(*tail, '--page', page, *(['--expect-url', location] if guard else []))

    def evaluate(expr):
        return json.loads(action('eval', '--expression', expr)['result'])

    def click(x, y):
        action('mouse', 'move', '--x', x, '--y', y)
        action('mouse', 'down', '--button', 'left')
        action('mouse', 'up', '--button', 'left')

    def shot(label):
        source = action('screenshot', guard=False)['path']
        shutil.copyfile(source, opts.output / f'{label}.png')

    def wait_for(predicate):
        until = time.monotonic() + 8
        while True:
            state = evaluate('r15.state()')
            if predicate(state):
                return state
            if time.monotonic() > until:
                raise RuntimeError(f'State did not settle: {state}')
            time.sleep(0.22)

    try:
        deadline = time.monotonic() + 40
        while not evaluate('!!window.r11?.ready'):
            if time.monotonic() > deadline:
                raise RuntimeError('CanvasKit did not mount')
            time.sleep(0.2)
        action('viewport', '--width', 1298, '--height', 1029, '--scale', 2, guard=False)
        evaluate('(async () => { await r11.load("vector"); return true; })()')
        time.sleep(0.55)
        env = evaluate('r11.environment()')
        assert env['canvasKitGpu'] and env['viewport'] == [1298, 1029, 2], env
        click(1264, 26)
        wait_for(lambda s: 'Exit presentation' in s['controls'])
        action('keypress', '--key', 'ArrowRight')
        click(1240, 1003)
        evaluate('r15.start("full session",false); true')
        click(1272, 26)
        full = wait_for(lambda s: s['fullscreen'] and 'Exit fullscreen' in s['controls'])
        shot('fullscreen')
        evaluate('window.r15Full = r15.stop(); r15.start("static in fullscreen",false); true')
        time.sleep(0.32)
        idle = evaluate('r15.stop()')
        assert not idle['submits'], idle
        evaluate('r15.start("exit fullscreen",false); true')
        action('keypress', '--key', 'Escape')
        returned = wait_for(lambda s: not s['fullscreen'] and 'Exit presentation' not in s['controls'])
        shot('returned')
        left = evaluate('r15.stop()')
        enter = evaluate('window.r15Full')
        assert any(e['type'] == 'fullscreenchange' and e['fullscreen'] and e['trusted'] for e in enter['events'])
        assert any(e['type'] == 'fullscreenchange' and not e['fullscreen'] and e['trusted'] for e in left['events'])
        evaluate('r15.start("closed idle",false); true')
        time.sleep(0.32)
        closed = evaluate('r15.stop()')
        assert not closed['submits'], closed
        data = dict(environment=env, full=full, returned=returned, enter=enter, idle=idle, left=left, closed=closed)
        (opts.output/'fullscreen.json').write_text(json.dumps(data, indent=2) + '\n')
        print('Fullscreen and Escape emitted trusted events; settled and closed canvas stayed idle.')
    finally:
        orca('tab', 'close', '--page', page)


if __name__ == '__main__':
    main()
