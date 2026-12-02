import assert from 'node:assert/strict';
import {setTimeout as sleep} from 'node:timers/promises';

export const inputs = [
  ['small', [[24, -32]]],
  ['intermediate', [[48, -64]]],
  ['edge', [[96, -128]]],
  ['over', [[120, -160]]],
  ['long', [[224, -168]]],
  ['horizontal', [[300, 0]]],
  ['reverse', [[-36, 144]]],
  ['split', [[60, -80], [60, -80]]],
];

// Only compare optical edges that are away from the opaque/viewport limits
// in both samples. A cropped rectangle can corroborate one axis, not both.
export function delta(before, after, id = 'C') {
  const origins = [before, after].map(p => p.plates[id]?.bounds);
  if (origins.some(e => !e)) return [null, null];
  const [a, b] = origins;
  const limits = p => [p.mask.left, p.mask.top, p.mask.right, p.mask.bottom];
  const [am, bm] = [before, after].map(limits);
  return [0, 1].map(axis => {
    const edges = [axis, axis + 2].filter(i => Math.abs(a[i] - am[i]) > 2 && Math.abs(b[i] - bm[i]) > 2);
    const changes = edges.map(i => b[i] - a[i]);
    if (!changes.length || Math.max(...changes) - Math.min(...changes) > 1.5) return null;
    return changes.reduce((u, v) => u + v) / changes.length;
  });
}

export async function exercise({b, view, record, select, wheel, hit, control, press, apiState}) {
  const product = !!apiState;
  const escape = () => product ? b.key('Escape') : press('Escape');
  const present = () => product ? hit('Present', 'button') : control('Present');
  const states = {};
  const launches = {};
  const largest = v => Object.entries(v.plates).sort((a, b) => b[1].area - a[1].area)[0]?.[0] ?? null;
  async function send(packets, gap) {
    for (const [dx, dy] of packets) {
      await wheel(dx, dy);
      if (gap) await sleep(gap);
    }
  }
  async function seed(tag, keep) {
    await select('C');
    await record(tag + '-selected', ['C'], {wait: 390});
    if (!keep) await escape();
    return record(tag + '-seed', keep ? ['C'] : [], {wait: 405, shot: tag === 'small' || keep});
  }
  const wheels = (p, input) => {
    const received = p.events.filter(e => e.kind === 'wheel' && e.trusted).map(e => [e.dx, e.dy]);
    // Chrome can deliver half the CDP device-pixel delta at DPR2. Qualify
    // against the actual DOM WheelEvent, not the automation argument.
    assert.equal(received.length, input.length, 'one real wheel event per packet');
    received.forEach((got, index) => {
      const wanted = input[index];
      const relative = wanted.flatMap((n, i) => n ? [got[i] / n] : []);
      assert(relative.every(v => v > 0 && v <= 1.01) && Math.max(...relative) - Math.min(...relative) < .02);
    });
    return received;
  };
  for (const [tag, packets] of inputs) {
    const before = await seed(tag, false);
    await send(packets, 55);
    const after = await record(tag + '-after', [], {shot: true, wait: 430});
    assert.equal(after.zoom, before.zoom, tag + ' must pan, not zoom');
    states[tag] = {input: packets, received: wheels(after, packets), zoom: after.zoom, measured: delta(before, after)};
  }

  // Contrast the original R77 delivered deltas with small compensated
  // packets that bring the two independently observed cameras to one pose.
  if (view[0] === 1298) {
    const small = states.small;
    const delivery = small.received[0][0] / small.input[0][0];
    const gains = small.measured.map((v, i) => -v / small.input[0][i]);
    assert(gains.every(g => g > 0));
    const aim = [-179.5, 160];
    const rapidPacket = [265.375 / delivery, -236.5 / delivery];
    const opticalPacket = aim.map((v, i) => -v / gains[i] / 10);
    for (const [tag, packets, spacing] of [
      ['rapid', [rapidPacket, rapidPacket], 0],
      ['optical', Array.from({length: 10}, () => opticalPacket), 60],
    ]) {
      const before = await seed(tag, true);
      await send(packets, spacing);
      const moved = await record(tag + '-moved', ['C'], {wait: 520, shot: true});
      const received = wheels(moved, packets);
      await escape();
      const clear = await record(tag + '-clear', [], {wait: 415, shot: true});
      await present();
      const stage = await record(tag + '-stage', undefined, {stage: true, shot: true, wait: 790});
      await escape();
      const closed = await record(tag + '-closed', undefined, {shot: true, wait: 780});
      launches[tag] = {input: packets, received, aim: tag === 'optical' ? aim : null,
        measured: delta(before, moved), beforeStage: clear.plates,
        largest: largest(stage), selected: closed.selected, exitZoom: closed.zoom};
      assert(launches[tag].largest);
      assert.deepEqual(closed.selected, ['R48 ' + launches[tag].largest]);
    }
  }
  return {view, states, launches};
}
