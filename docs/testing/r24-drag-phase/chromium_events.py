"""Join actual Chrome JSON track IDs, not inter-process nearest timestamps.

The only cross-clock tolerance is renderer performance.now() to its native
trace markers, so rounded DOM/bridge timestamps can be located in native slices.
All Chrome-to-Chrome joins retain the input, main, surface and display keys.
"""
from bisect import bisect_right
from collections import defaultdict
import gzip
import json
from statistics import median


def group(rows, key):
    result = defaultdict(list)
    for row in rows:
        result[key(row)].append(row)
    return result


def unique(rows):
    return rows[0] if len(rows) == 1 else None


def stamp(event):
    return event['ts'] if event else None


def contains(event, ts, tolerance=0):
    return event['ts'] - tolerance <= ts <= event['ts'] + event.get('dur', 0) + tolerance


def arg(events, obj, field, value):
    return [e for e in events if e['args'].get(obj, {}).get(field) == value]


class Chromium:
    """Decode the observed Chromium 158 trace schema, with explicit missing joins."""

    def __init__(self, path, marks):
        with gzip.open(path, 'rt') as handle:
            raw = json.load(handle)
        events = raw['traceEvents']
        self.events = group(events, lambda e: e['name'])
        self.metadata = {k: raw['metadata'].get(k) for k in ('clock-domain', 'revision', 'user-agent')}
        anchors = [(unique(self.events[key]), js_time) for key, js_time in marks.values()]
        assert len(anchors) == 2 and all(e and e['ph'] == 'I' for e, _ in anchors), 'missing Chrome clock markers'
        self.pid, self.tid = anchors[0][0]['pid'], anchors[0][0]['tid']
        self.offsets = []
        for e, js in anchors:
            assert (e['pid'], e['tid']) == (self.pid, self.tid)
            assert abs(e['args']['data']['startTime'] - js) < .001
            self.offsets.append(e['ts'] - 1000 * js)
        self.offset = median(self.offsets)
        self.skew = max(self.offsets) - min(self.offsets)
        assert self.skew < 230, f'drifting marker clocks: {self.skew} µs'
        self.window = [e['ts'] for e, _ in anchors]
        self.raw_count = len(events)

        sends = self.complete('SendBeginMainFrame', pid=self.pid)
        send_by_id = group(sends, lambda e: e['args']['main_frame_pipeline']['main_frame_id'])
        self.main = []
        for e in self.complete('ProxyMain::BeginMainFrame', pid=self.pid, tid=self.tid):
            if not self.window[0] <= e['ts'] <= self.window[1]:
                continue
            mid = e['args']['main_frame_pipeline']['main_frame_id']
            send = unique(send_by_id[mid])
            if not send:
                continue
            key = send['args']['main_frame_pipeline']['begin_frame_id']
            assert key['sequence_number'] == e['args']['begin_frame_id']
            self.main.append({'source': key['source_id'], 'seq': key['sequence_number'], 'start': e['ts'],
                              'end': e['ts'] + e.get('dur', 0), 'send': send['ts'], 'id': mid,
                              'compositorTid': send['tid'], 'threadCpuUs': e.get('tdur')})
        self.main.sort(key=lambda e: e['start'])
        assert self.main, 'no target BeginMainFrame with matching SendBeginMainFrame ID'
        self.main_by_key = group(self.main, lambda m: (m['source'], m['seq']))
        self.impl_tids = {m['compositorTid'] for m in self.main}

        observed = self.complete('Scheduler::BeginFrame', pid=self.pid)
        grid_keys = {}
        for e in observed:
            if e['tid'] not in self.impl_tids:
                continue
            args = e['args']['args']
            seq, t = args['sequence_number'], args['frame_time_us']
            key = (e['tid'], seq, t)
            if self.window[0] - args['interval_us'] <= t <= self.window[1]:
                grid_keys.setdefault(key, {'seq': seq, 'tick': t, 'deadline': args['deadline_us'],
                                           'interval': args['interval_us'], 'scheduler': e['ts'], 'tid': e['tid']})
        self.grid = sorted(grid_keys.values(), key=lambda d: d['tick'])
        self.grid_times = [g['tick'] for g in self.grid]
        self.grid_by_key = group(self.grid, lambda g: (g['tid'], g['seq']))
        assert len(self.grid) > 2, 'no renderer BeginFrame grid'

        reporters = [e for e in self.events['PipelineReporter'] if e['ph'] == 'b' and e['pid'] == self.pid]
        def reporter_key(e):
            info = e['args']['frame_reporter']
            return info['frame_source'], info['frame_sequence']
        self.reporter_by_key = group(reporters, reporter_key)
        gfx = self.complete('Graphics.Pipeline')
        self.gfx = group((e for e in gfx if 'chrome_graphics_pipeline' in e['args']),
                         lambda e: e['args']['chrome_graphics_pipeline']['step'])
        self.draw_pairs = self.async_pairs('Graphics.Pipeline.DrawAndSwap')
        self.feedback = {(e['pid'], e['tid'], e['ts']) for e in self.complete('Display::FrameDisplayed')}
        flow = self.complete('LatencyInfo.Flow')
        self.flow = group((e for e in flow if 'chrome_latency_info' in e['args']),
                          lambda e: e['args']['chrome_latency_info']['trace_id'])
        self.event_latency = group((e['args']['event_latency'] for e in self.events['EventLatency']
                                    if e['ph'] == 'b' and e['pid'] == self.pid),
                                   lambda e: e['event_latency_id'])
        self.ca_predictions = self.complete('CommitPresentedFrameToCA')

    def complete(self, name, pid=None, tid=None):
        return [e for e in self.events[name] if e['ph'] in ('X', 'I') and
                (pid is None or e['pid'] == pid) and (tid is None or e['tid'] == tid)]

    def async_pairs(self, name):
        """Reject unmatched/nested reused track keys instead of guessing a pairing."""
        result = []
        tracks = group((e for e in self.events[name] if e['ph'] in ('b', 'e')),
                       lambda e: (e['pid'], e['tid'], tuple(sorted(e.get('id2', {}).items())), e.get('id')))
        for entries in tracks.values():
            opened = []
            for e in sorted(entries, key=lambda x: x['ts']):
                if e['ph'] == 'b':
                    opened.append(e)
                elif len(opened) == 1:
                    result.append((opened.pop(), e))
                elif opened:
                    # More than one begin under the same legacy JSON track ID
                    # would make presentation identification ambiguous.
                    break
        return result

    def us(self, ms):
        return round(self.offset + 1000 * ms)

    def main_at(self, ts, stop=None, tolerance=0):
        return unique([m for m in self.main if m['start'] - tolerance <= ts and
                       (stop if stop is not None else ts) <= m['end'] + tolerance])

    def phase(self, stamp_us):
        i = bisect_right(self.grid_times, stamp_us) - 1
        if i < 0:
            return None
        tick = self.grid[i]
        phase = (stamp_us - tick['tick']) / 1000
        # Don't extrapolate future BeginFrames over missing source records.
        if phase >= tick['interval'] / 1000 + .2:
            return None
        return phase

    def grid_for(self, main, seq=None):
        return unique(self.grid_by_key[main['compositorTid'], seq if seq is not None else main['seq']])

    def skipped_viz_reason(self, grid):
        received = unique([e for e in arg(self.gfx['STEP_RECEIVE_BEGIN_FRAME'], 'chrome_graphics_pipeline',
                                         'frame_sequence', grid['seq']) if (e['pid'], e['tid']) == (self.pid, grid['tid'])])
        if received:
            surface = received['args']['chrome_graphics_pipeline']['surface_frame_trace_id']
            skipped = unique(arg(self.gfx['STEP_DID_NOT_PRODUCE_COMPOSITOR_FRAME'], 'chrome_graphics_pipeline',
                                 'surface_frame_trace_id', surface))
            if skipped:
                return skipped['args']['chrome_graphics_pipeline'].get('frame_skipped_reason')
        return None

    def frame(self, enter, submit, raf_timestamp, input_id=None):
        main = self.main_at(self.us(enter), self.us(submit), tolerance=150)
        if not main:
            return {}
        key = (main['source'], main['seq'])
        grid = self.grid_for(main)
        out = {'main': main, 'grid': grid}
        if not grid or abs(grid['tick'] - self.us(raf_timestamp)) > 300:
            out['inconsistentRafClock'] = True
            return out
        reporters = [e['args']['frame_reporter'] for e in self.reporter_by_key[key]
                     if e['tid'] == main['compositorTid']]
        # A delayed commit can fork a partial/no-main reporter under the same
        # BeginFrame ID. It isn't the primary reporter for this main-thread
        # draw. Require one unambiguous primary record plus aggregation IDs.
        out['forkedReporters'] = [r['state'] for r in reporters if r.get('frame_type') == 'FORKED']
        reporters = [r for r in reporters if r.get('frame_type') != 'FORKED']
        report = unique(reporters)
        if not report:
            return out
        out['reporter'] = report
        original_surface, original_display = report.get('surface_frame_trace_id'), report.get('display_trace_id')
        surface, display = original_surface, original_display
        submitted = self.gfx['STEP_SUBMIT_COMPOSITOR_FRAME']
        submit_ev = unique(arg(submitted, 'chrome_graphics_pipeline', 'surface_frame_trace_id', surface))
        via = 'begin-frame-surface-id'
        # A late main commit can be taken on a *different* surface tick. If
        # Chromium carried the exact arming input ID to its submitted frame,
        # track that actual output surface instead of joining a stale reporter
        # surface with the later display ID merely because the times are close.
        input_commit = unique([e for e in submitted if input_id is not None and
                               input_id in e['args']['chrome_graphics_pipeline'].get('latency_ids', [])])
        if input_commit and input_commit['ts'] >= self.us(submit)-150:
            resulting = input_commit['args']['chrome_graphics_pipeline']['surface_frame_trace_id']
            by_surface = unique([e for e in self.gfx['STEP_SURFACE_AGGREGATION'] if
                                 resulting in e['args']['chrome_graphics_pipeline']['aggregated_surface_frame_trace_ids'] and
                                 e['ts'] >= input_commit['ts']])
            if by_surface:
                displayed = by_surface['args']['chrome_graphics_pipeline']['display_trace_id']
                event_latency = unique(self.event_latency[input_id])
                if event_latency and event_latency.get('display_trace_id') == displayed:
                    surface, display, submit_ev = resulting, displayed, input_commit
                    via = 'latency-id-and-display-id'
        if not surface or not display or not submit_ev or submit_ev['ts'] < self.us(submit)-150:
            out['vizJoinMissing'] = 'unproven surface submit after this bridge'
            return out
        received = unique(arg(self.gfx['STEP_RECEIVE_COMPOSITOR_FRAME'], 'chrome_graphics_pipeline',
                              'surface_frame_trace_id', surface))
        aggreg = unique(arg(self.gfx['STEP_SURFACE_AGGREGATION'], 'chrome_graphics_pipeline', 'display_trace_id', display))
        if not aggreg:
            out['vizJoinMissing'] = 'display aggregation not unique'
            return out
        if surface not in aggreg['args']['chrome_graphics_pipeline']['aggregated_surface_frame_trace_ids']:
            out['vizJoinMissing'] = 'reporter surface not in named display aggregation'
            return out
        def display_step(name):
            return unique(arg(self.gfx[name], 'chrome_graphics_pipeline', 'display_trace_id', display))
        swap = display_step('STEP_SEND_BUFFER_SWAP')
        gpu = display_step('STEP_BUFFER_SWAP_POST_SUBMIT')
        finish = display_step('STEP_FINISH_BUFFER_SWAP')
        ack = display_step('STEP_SWAP_BUFFERS_ACK')
        out['viz'] = {'join': via, 'surfaceId': surface, 'displayId': display,
                      'surfaceSubmit': stamp(submit_ev), 'received': stamp(received), 'aggregated': stamp(aggreg),
                      'swapSend': stamp(swap), 'swapFinish': stamp(finish), 'swapAck': stamp(ack),
                      'gpuThreadPostSubmit': stamp(gpu), 'gpuThreadSliceWallUs': gpu.get('dur') if gpu else None,
                      'gpuThreadSliceCpuUs': gpu.get('tdur') if gpu else None,
                      'latencyIds': submit_ev['args']['chrome_graphics_pipeline'].get('latency_ids', []) if submit_ev else []}
        candidate = display_step('STEP_DRAW_AND_SWAP')
        if candidate:
            pair = unique([(begin, end) for begin, end in self.draw_pairs if
                           (begin['pid'], begin['tid']) == (candidate['pid'], candidate['tid']) and
                           contains(candidate, begin['ts'])])
            if pair and (pair[1]['pid'], pair[1]['tid'], pair[1]['ts']) in self.feedback:
                out['viz']['headlessFeedback'] = pair[1]['ts']
        if gpu:
            ca = unique([e for e in self.ca_predictions if (e['pid'], e['tid']) == (gpu['pid'], gpu['tid'])
                         and contains(gpu, e['ts'])])
            if ca:
                out['viz']['macCALayerNowToDisplay'] = ca['args'].get('now_to_display')
        return out

    def input_moves(self):
        rows = []
        for e in self.events['InputLatency::MouseMove']:
            if e['ph'] != 'b' or not self.window[0] <= e['ts'] <= self.window[1]:
                continue
            data = e['args']['chrome_latency_info']
            components = {c['component_type']: c['time_us'] for c in data['component_info']}
            tid = data['trace_id']
            flow = self.flow[tid]
            def step(name, thread=None):
                return stamp(unique([f for f in flow if f['args']['chrome_latency_info']['step'] == name and
                                     (thread is None or (f['pid'], f['tid']) == (self.pid, thread))]))
            orig = components['COMPONENT_INPUT_EVENT_LATENCY_ORIGINAL']
            impl = stamp(unique([f for f in flow if f['args']['chrome_latency_info']['step'] ==
                                 'STEP_HANDLE_INPUT_EVENT_IMPL' and f['pid'] == self.pid and f['tid'] in self.impl_tids]))
            main = step('STEP_HANDLE_INPUT_EVENT_MAIN', self.tid)
            identity = unique(self.event_latency[tid])
            rows.append({'traceId': tid, 'original': orig, 'phaseMs': self.phase(orig),
                         'browserRwh': components.get('COMPONENT_INPUT_EVENT_LATENCY_BEGIN_RWH'),
                         'sendMojo': step('STEP_SEND_DISPATCH_EVENT_MOJO_MESSAGE'), 'impl': impl, 'main': main,
                         'isCoalesced': data.get('is_coalesced'), 'eventLatency': identity,
                         'components': components})
        return sorted(rows, key=lambda e: e['original'])
