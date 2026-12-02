#!/usr/bin/env python3
"""Recompute the phase study from the archived browser and bridge evidence."""
import argparse
from bisect import bisect_right
from collections import Counter, defaultdict
import gzip
import json
import math
from pathlib import Path
from statistics import median

from chromium_events import Chromium, unique


def percentiles(values):
    xs = sorted(v for v in values if v is not None)
    if not xs:
        return {'n': 0}
    return {'n': len(xs), **{f'p{p}': round(xs[math.ceil(len(xs)*p/100)-1], 3) for p in (50, 95, 99)}}


def differences(xs):
    return [b-a for a, b in zip(xs, xs[1:])]


def delta(after, before):
    return (after-before)/1000 if after is not None and before is not None else None


def phases(observed, target, stats):
    have = sorted(x for x in observed if x is not None)
    bins = Counter(str(min(int(value//4), 4)*4) for value in have)
    stats['phaseBinsByStartMs'] = {k: bins[k] for k in ('0', '4', '8', '12', '16')}
    if target is not None:
        # These are descriptive controls, not pass/fail latency limits.
        span = 1000/60
        stats['sourcePhaseWithin2MsOfTarget'] = sum(abs((x-target+span/2) % span-span/2) <= 2 for x in have)
    return have


def find_pose_path(record):
    r19 = record['trace']['r19']
    pressed = unique([e for e in r19['pointers'] if e['type'] == 'pointerdown' and e['buttons'] == 1])
    assert pressed and pressed['trusted']
    moves = [e for e in r19['inputs'] if e['type'] == 'mousemove' and e['buttons'] == 1]
    point_moves = [p for p in r19['pointers'] if p['type'] == 'pointermove' and p['buttons'] == 1]
    by_request = {r['id']: r for r in r19['requests']}
    frames = []
    motion = []
    prior = None
    move_rows = []
    for move in moves:
        pointer = unique([p for p in point_moves if abs(p['eventAt']-move['eventAt']) < .001])
        dx = pointer['client'][0] - pressed['client'][0] if pointer else None
        move_rows.append({**move, 'dx': dx, 'pointerCoalesced': len(pointer.get('coalesced', [])) if pointer else None})
    for frame in r19['draws']:
        glass = frame.get('glass')
        if not glass or not glass['rasterized'] or not frame.get('raf'):
            continue
        x = glass['rect'][0]
        if prior is None:
            x0 = x
        frame = {**frame, 'x': x, 'dx': x-x0}
        frame['latest'] = next((m for m in reversed(move_rows) if m['ended'] <= frame['begin']+.11), None)
        if frame['latest'] and frame['latest']['dx'] is not None:
            frame['latestMatchesPose'] = abs(frame['latest']['dx']-frame['dx']) < .12
        frames.append(frame)
        if prior is not None and abs(prior-x) > .01:
            motion.append(frame)
        prior = x
    eligible = [m for m in move_rows if m['dx'] is not None and m['dx'] > 2]
    armed = [r for m in eligible for r in m['armed']]
    also_pending = [r for m in eligible if not m['armed'] for r in m['pendingAtEntry']]
    assert all(r in by_request for r in armed+also_pending)
    return frames, motion, move_rows, eligible, by_request


def raf_phase(times, time, period):
    i = bisect_right(times, time) - 1
    if i < 0 or time-times[i] > period+.2:
        return None
    return time-times[i]


def chrome_holes(chrome, motion, moves, sources, requests):
    holes = []
    odd_matches = []
    by_index = {m['index']: m for m in moves}
    by_trace_id = {s['traceId']: s for s in sources}
    for before, after in zip(motion, motion[1:]):
        gap = after['raf']['time']-before['raf']['time']
        if gap <= 25:  # > 1.5 cycles at the observed 60 Hz; diagnostic only.
            continue
        b, a = before['chrome'].get('main'), after['chrome'].get('main')
        prior_grid, next_grid = before['chrome'].get('grid'), after['chrome'].get('grid')
        if not b or not a or b['source'] != a['source'] or not prior_grid or not next_grid:
            odd_matches.append({'from': before['raf']['time'], 'to': after['raf']['time'], 'intervalMs': gap})
            continue
        last_applied = before['latest']['eventAt'] if before.get('latest') else -1
        next_arm = by_index.get(after['raf'].get('input'), {})
        next_native = by_trace_id.get(next_arm.get('matchedNativeInput'))
        observed = [g for g in chrome.grid if g['tid'] == b['compositorTid'] and
                    prior_grid['tick'] < g['tick'] < next_grid['tick']]
        # Native sequence numbers can jump by more than the timestamp delta
        # would indicate. Count crossed logical periods, preserve real observed
        # tick records, and don't fabricate IDs/times for unobserved periods.
        crossed = round((next_grid['tick']-prior_grid['tick'])/prior_grid['interval']) - 1
        unobserved = max(0, crossed-len(observed))
        for grid in observed+[None]*unobserved:
            seq = grid['seq'] if grid else None
            main = unique(chrome.main_by_key[b['source'], seq]) if grid else None
            row = {'fromSeq': b['seq'], 'toSeq': a['seq'], 'skippedSequence': seq, 'gapMs': gap,
                   'previousRaf': before['raf']['time'], 'nextRaf': after['raf']['time'],
                   'previousGlassX': before['x'], 'nextGlassX': after['x'], 'main': main, 'grid': grid,
                   'previousBridgeCrossedItsDeadline': chrome.us(before['submit']) > prior_grid['deadline']}
            cutoff = main['start'] if main else grid['scheduler'] if grid else None
            if cutoff is None:
                row['class'] = 'no-observed-impl-or-main'
                holes.append(row)
                continue
            ack = before['chrome'].get('viz', {}).get('swapAck')
            row['vizDidNotProduceReason'] = chrome.skipped_viz_reason(grid)
            row['previousBridgeFinishedBeforeCut'] = chrome.us(before['submit']) < cutoff
            row['previousSwapAckBeforeCut'] = ack < cutoff if ack is not None else None
            row['previousSwapAck'] = ack
            row['appArmedAtCut'] = [r['id'] for r in requests.values() if chrome.us(r['at']) <= cutoff and
                                    ('calledAt' not in r or chrome.us(r['calledAt']) > cutoff)]
            row['deliveredInBmf'] = [d['index'] for d in moves if main and
                                     chrome.main_at(chrome.us(d['started']), tolerance=150) == main]
            row['nextInputAlreadyInImpl'] = [s['traceId'] for s in sources if
                                             chrome.us(last_applied)+170 < s['original'] and s['main'] is not None and
                                             s['impl'] is not None and s['impl'] <= cutoff < s['main'] <= a['end'] and
                                             (not main or s['main'] > main['end'])]
            row['nextOriginalAfterCut'] = next((s['traceId'] for s in sources if cutoff < s['original'] <= a['end']), None)
            row['nextPaintArmingInput'] = {'appInputIndex': next_arm.get('index'),
                                           'chromeInputId': next_native['traceId'] if next_native else None,
                                           'originalAfterCutMs': delta(next_native['original'], cutoff) if next_native else None,
                                           'implAfterCutMs': delta(next_native['impl'], cutoff) if next_native else None,
                                           'mainAfterCutMs': delta(next_native['main'], cutoff) if next_native else None}
            if next_native:
                row['nextPaintArmingInput']['nextBeginMainSequence'] = a['seq']
            row['class'] = ('impl-begin-without-main' if not main else
                            'app-raf-pending-at-cut' if row['appArmedAtCut'] else
                            'held-delivery-without-moving-submit' if row['deliveredInBmf'] else 'main-with-no-held-delivery')
            holes.append(row)
    return holes, odd_matches


def read_trial(folder):
    d = json.loads((folder/'record.json').read_text())
    assert d['checked'], f'{folder}: replay/quality gate not complete'
    frames, motion, moves, eligible, requests = find_pose_path(d)
    assert motion and all('calledAt' in r for r in requests.values())
    trace = d['trace']
    period = 1000/60
    raf = sorted(set(r['time'] for r in d['anchor']) | set(r['timestamp'] for r in trace['raf']))
    native = None
    if d['lane'] == 'trace':
        assert not d['receipt']['dataLossOccurred']
        native = Chromium(folder/'chromium.json.gz', d['marks'])
    sources = native.input_moves() if native else []
    for m in moves:
        m['phaseFromDomStampMs'] = raf_phase(raf, m['eventAt'], period)
        if native:
            # Match a delivered event to the same original timestamp, not to
            # the next compositor frame. Check the native delivery slice too.
            move_main = native.main_at(native.us(m['started']), tolerance=150)
            m['main'] = move_main
            candidates = [s for s in sources if abs(s['original']-native.us(m['eventAt'])) <= 170 and
                          s['main'] is not None and s['main'] <= native.us(m['started'])+150 and
                          native.us(m['started'])-s['main'] <= 1100]
            match = unique(candidates)
            m['matchedNativeInput'] = match['traceId'] if match else None
            m['nativeMatchesMain'] = native.main_at(match['main']) == move_main if match else None
    native_by_app = {m['index']: m.get('matchedNativeInput') for m in moves}
    for f in frames:
        if native:
            f['chrome'] = native.frame(f['begin'], f['submit'], f['raf']['time'], native_by_app.get(f['raf'].get('input')))

    has_displacement = [f for f in motion if f.get('latestMatchesPose')]
    stats = {'mode': d['mode'], 'lane': d['lane'], 'round': d['round'], 'ordinal': d['ordinal'], 'record': folder.name,
             'scheduledMoves': len(d['driver']['dispatch']), 'trustedMouseMoves': len(moves),
             'trustedPointerMoves': d['checked']['pointerMoves'], 'pairedDomMoves': sum(m['dx'] is not None for m in moves),
             'extraPointerSamples': sum(max(0, (m['pointerCoalesced'] or 0)-1) for m in moves),
             'submissions': len(trace['draws']), 'movingSubmissions': len(motion), 'poseMatchesLatestMouse': len(has_displacement),
             'activeMovesArming': sum(bool(m['armed']) for m in eligible),
             'activeMovesWithExistingRequest': sum(not m['armed'] and bool(m['pendingAtEntry']) for m in eligible),
             'activeMovesWithoutRequestOrExisting': sum(not m['armed'] and not m['pendingAtEntry'] for m in eligible),
             'idleSubmissions': len(d['idle']['draws']), 'geometry': {k: d['checked'][k] for k in ('starting', 'end', 'undone')},
             'mainRafTicks': len(trace['raf']), 'driverClockHalfRttBestMs': d['clocks']['before']['maxErrorMs'],
             'driverClockOffsetChangeMs': d['clocks']['after']['offset']-d['clocks']['before']['offset']}
    all_draw_gaps = differences([f['submit'] for f in frames])
    motion_gaps = differences([f['submit'] for f in motion])
    motion_raf_gaps = differences([f['raf']['time'] for f in motion])
    pdown = next(d for d in trace['r19']['inputs'] if d['type'] == 'mousedown')
    series = {'driverSchedulingError': [r['send']-r['target'] for r in d['driver']['dispatch']],
              'domStampPhase': [m['phaseFromDomStampMs'] for m in moves],
              'appSubmitIntervalIncludingPressRelease': all_draw_gaps, 'movingSubmitInterval': motion_gaps,
              'pageRafInterval': differences([tick['timestamp'] for tick in trace['raf']]),
              'pageRafCallbackEntryInterval': differences([tick['enteredMs'] for tick in trace['raf']]),
              'bridgeCpu': [f['submit']-f['begin'] for f in motion],
              'bridgeBeforeEndFrameWall': [f['endCall']-f['begin'] for f in motion],
              'bridgeEndFrameWall': [f['submit']-f['endCall'] for f in motion],
              'domTimestampToListener': [m['started']-m['eventAt'] for m in moves],
              'listenerCpu': [m['ended']-m['started'] for m in eligible],
              'acceptedRequestToCallback': [r['calledAt']-r['at'] for r in requests.values()],
              'latestMatchingInputListenerToSubmit': [f['submit']-f['latest']['started'] for f in has_displacement],
              'latestMatchingInputOriginalToSubmit': [f['submit']-f['latest']['eventAt'] for f in has_displacement]}
    stats['movingGapsAbove25MsByRaf'] = sum(v > 25 for v in motion_raf_gaps)
    stats['movingGapsAbove25MsBySubmit'] = sum(v > 25 for v in motion_gaps)
    stats['pressTimestampToFirstSubmitMs'] = round(frames[0]['submit']-pdown['eventAt'], 3)
    stats['pressTimestampToFirstMovingSubmitMs'] = round(motion[0]['submit']-pdown['eventAt'], 3)
    target = d['driver']['plan'].get('targetAfterRaf') if d['mode'] in ('early', 'late') else None
    if native:
        series['phase'] = phases([s['phaseMs'] for s in sources], target, stats)
        series['originalToCompositorInputImpl'] = [delta(s['impl'], s['original']) for s in sources]
        series['implToRendererMainByLatencyId'] = [delta(s['main'], s['impl']) for s in sources]
        stats['chromiumInputLatencyOriginals'] = len(sources)
        stats['chromiumCoalescedOriginals'] = sum(s['isCoalesced'] is True for s in sources)
        stats['nativeDomTimeMatches'] = sum(m.get('matchedNativeInput') is not None for m in moves)
        stats['domMovesInsideMainFrameRounded'] = sum(m.get('main') is not None for m in moves)
        stats['nativeMovesDeliveredInsideMainFrame'] = sum(s['main'] is not None and native.main_at(s['main']) is not None
                                                          for s in sources)
        stats['nativeMovesDeliveredOutsideMainFrame'] = sum(s['main'] is not None and not native.main_at(s['main']) for s in sources)
        stats['movesRequestHasSameMainAsCallback'] = sum(
            m.get('main') is not None and any(m['main'] == native.main_at(native.us(requests[x]['calledAt']), tolerance=150)
                                              for x in m['armed']) for m in moves)
        per_phase = defaultdict(list)
        for s in sources:
            if s['phaseMs'] is not None:
                per_phase[str(min(int(s['phaseMs']//4), 4)*4)].append(delta(s['main'], s['impl']))
        stats['implToMainByPhaseBin'] = {bin_ms: percentiles(vals) for bin_ms, vals in sorted(per_phase.items())}
        holes, odd = chrome_holes(native, motion, moves, sources, requests)
        stats['missedSlots'] = dict(Counter(h['class'] for h in holes))
        stats['missedSlotsWithoutJoin'] = len(odd)
        stats['missedSlotsNextInputAlreadyInImpl'] = sum(bool(h.get('nextInputAlreadyInImpl')) for h in holes)
        stats['missedSlotsNextPaintArmAfterBmfStart'] = sum(
            (h.get('nextPaintArmingInput', {}).get('implAfterCutMs') or 0) > 0 for h in holes)
        stats['missedSlotsArmingInputNativeJoin'] = sum(
            h.get('nextPaintArmingInput', {}).get('chromeInputId') is not None for h in holes)
        stats['missedSlotsPreviousSwapAckBeforeCut'] = sum(h.get('previousSwapAckBeforeCut') is True for h in holes)
        stats['missedSlotsPreviousSwapAckNotBeforeCut'] = sum(h.get('previousSwapAckBeforeCut') is False for h in holes)
        stats['missedSlotsPreviousBridgeFinishedBeforeCut'] = sum(h.get('previousBridgeFinishedBeforeCut') is True for h in holes)
        stats['missedSlotsPreviousBridgeCrossedItsDeadline'] = sum(h['previousBridgeCrossedItsDeadline'] for h in holes)
        stats['missedSlotsReasonFromViz'] = dict(Counter(h['vizDidNotProduceReason'] for h in holes if h.get('vizDidNotProduceReason')))
        v = [f['chrome'].get('viz', {}) for f in motion]
        stats['movingSubmitWithBmf'] = sum(bool(f['chrome'].get('main')) for f in motion)
        stats['movingSubmitWithClockConsistentBmf'] = sum(bool(f['chrome'].get('grid')) and not
                                                       f['chrome'].get('inconsistentRafClock') for f in motion)
        stats['movingSubmitWithSurfaceAndDisplay'] = sum(bool(viz) for viz in v)
        stats['movingSubmitVizJoinMethod'] = dict(Counter(viz['join'] for viz in v if viz))
        stats['movingSubmitWithoutSurfaceJoin'] = dict(Counter(f['chrome'].get('vizJoinMissing', 'other')
                                                               for f in motion if not f['chrome'].get('viz')))
        stats['movingFrameReporterStates'] = dict(Counter(f['chrome'].get('reporter', {}).get('state', 'missing') for f in motion))
        stats['movingFrameReporterForkStates'] = dict(Counter(state for f in motion for state in f['chrome'].get('forkedReporters', [])))
        stats['movingSubmissionsPastBeginFrameDeadline'] = sum(
            f['chrome'].get('grid') is not None and native.us(f['submit']) > f['chrome']['grid']['deadline'] for f in motion)
        stats['movingSubmitWithFeedback'] = sum(viz.get('headlessFeedback') is not None for viz in v)
        stats['feedbackAtOrBeforeSwapAck'] = sum(viz.get('headlessFeedback', float('inf')) <= viz['swapAck']
                                               for viz in v if viz.get('swapAck') is not None)
        stats['macCAGpuProcessNowToDisplay'] = dict(Counter(str(viz['macCALayerNowToDisplay']) for viz in v
                                                           if 'macCALayerNowToDisplay' in viz))
        stats['markerSkewUs'] = round(native.skew, 2)
        stats['rawChromeEventCount'] = native.raw_count
        series['beginMainFrameThreadCpu'] = [main['threadCpuUs']/1000 for f in motion
                                             if (main := f['chrome'].get('main')) and main['threadCpuUs'] is not None]
        series['appSubmitToVizReceive'] = [delta(viz.get('received'), native.us(f['submit'])) for f, viz in zip(motion, v)]
        series['vizReceiveToSwapAck'] = [delta(viz.get('swapAck'), viz.get('received')) for viz in v]
        series['appSubmitToHeadlessFeedback'] = [delta(viz.get('headlessFeedback'), native.us(f['submit']))
                                                 for f, viz in zip(motion, v)]
        series['headlessFeedbackMinusSwapAck'] = [delta(viz.get('headlessFeedback'), viz.get('swapAck')) for viz in v]
        series['gpuProcessPostSubmitSliceWall'] = [viz.get('gpuThreadSliceWallUs')/1000 for viz in v
                                                   if viz.get('gpuThreadSliceWallUs') is not None]
        series['gpuProcessPostSubmitSliceCpu'] = [viz.get('gpuThreadSliceCpuUs')/1000 for viz in v
                                                  if viz.get('gpuThreadSliceCpuUs') is not None]
    else:
        series['phase'] = phases(series['domStampPhase'], target, stats)
        holes, odd = [], []
    if d['lane'] == 'gpu':
        samples = [(f, f.get('gpu', {})) for f in motion]
        series['webglTimerQueryGpuWork'] = [g['nanoseconds']/1e6 for _, g in samples if 'nanoseconds' in g]
        series['webglPollReadyAfterSubmit'] = [g['readyAt']-f['submit'] for f, g in samples if 'nanoseconds' in g]
        stats['gpuTimerQuerySupported'] = trace['r19']['gpuSupported']
        stats['gpuTimerMissingOrDisjoint'] = len(samples)-len(series['webglTimerQueryGpuWork'])
    stats['ms'] = {name: percentiles(values) for name, values in series.items()}
    details = {'sources': sources, 'motion': motion, 'moves': moves, 'holes': holes, 'unmatchedGaps': odd,
               'chromeSources': native.metadata if native else None}
    return stats, series, details


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument('output', type=Path)
    cli.add_argument('runs', nargs='+', type=Path)
    args = cli.parse_args()
    args.output.mkdir()
    runs = []
    pool = defaultdict(lambda: defaultdict(list))
    environments = []
    for directory in args.runs:
        environment = json.loads((directory/'environment.json').read_text())
        expected = json.loads((directory/'complete.json').read_text())['trials']
        cases = sorted(directory.glob('*/record.json'))
        assert len(cases) == expected, f'{directory}: incomplete trials'
        environments.append(environment)
        for case in cases:
            stats, series, details = read_trial(case.parent)
            runs.append(stats)
            key = stats['lane']+'-'+stats['mode']
            for k, v in series.items():
                pool[key][k].extend(v)
            path = args.output/(stats['lane']+'-'+stats['record']+'.detail.json.gz')
            with gzip.open(path, 'xt') as handle:
                json.dump(details, handle, separators=(',', ':'))
    if environments:
        ref = environments[0]
        for current in environments[1:]:
            assert current['build'] == ref['build'] and current['fixtures'] == ref['fixtures']
            assert current['workload'] == ref['workload'] and current['browser']['version'] == ref['browser']['version']
            assert all(current['context'][k] == ref['context'][k] for k in ('viewport', 'backing', 'unmaskedRenderer'))
    pooled = {case: {k: percentiles(v) for k, v in vals.items()} for case, vals in pool.items()}
    # One line per cohort or trial; the expanded timeline remains separate.
    line = lambda x: json.dumps(x, separators=(',', ':'))
    rows = ['{', '  "trials": [', ',\n'.join('    '+line(r) for r in runs), '  ],', '  "pooledMs": {',
            ',\n'.join(f'    {line(k)}: {line(v)}' for k, v in pooled.items()), '  },',
            '  "build": '+line(environments[0]['build'])+',', '  "fixtures": '+line(environments[0]['fixtures']), '}', '']
    (args.output/'summary.json').write_text('\n'.join(rows))


if __name__ == '__main__':
    main()
