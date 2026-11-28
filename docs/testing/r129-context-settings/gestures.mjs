import assert from 'node:assert/strict';
import { setTimeout as delay } from 'node:timers/promises';
import { until } from '../../../tools/replay-layer-tree-browser.mjs';

const center = ([x, y, w, h]) => [x + w / 2, y + h / 2];

// Keep both test layers in view without changing the 100% camera.
export async function measureSnaps(b, ui, size, open, dismiss, shot) {
  const [w, h] = size;
  const read = async () => {
    const { fields } = await ui();
    if (Object.keys(fields).length !== 4) return null;
    return Object.fromEntries(Object.entries(fields).map(([k, v]) => [k, Number(v.replace('−', '-'))]));
  };
  const position = name => until(read, name);
  const pace = async () => { await b.stable(); await delay(110); };
  const zoom = (await ui()).zoomText;
  assert.equal(zoom, '100%', 'compare CSS distances on the observed camera');
  const left = await position('first selected Rectangle inspector');
  const start = [w * 0.57 + 83, h * 0.42 + 110];
  // Escape returned focus to a Layers row. Re-enter the canvas keyboard domain.
  await b.click([start[0] + 15, start[1] - 23]);
  await b.key('r', 'KeyR');
  await pace();
  await b.drag(start, [start[0] + 30, start[1] + 47]);
  await pace();
  await shot('second-rectangle');
  const initial = await position('second selected Rectangle inspector');
  assert.equal(initial.H, left.H, 'two equally high Rectangles');
  assert(initial.X > left.X + left.W && initial.Y > left.Y + 90);
  const mouse = [start[0] + 15, start[1] + 23];
  const mod = await b.js('navigator.platform.includes("Mac")') ? 4 : 2;

  async function toggle(label, enabled) {
    const current = (await ui()).rows.find(v => v.selected === 'true');
    assert(current, 'select a visible Layers row before testing its menu');
    const target = [199, center(current.box)[1]];
    const state = await open(target);
    const option = state.child.items.find(i => i.label === label);
    assert.equal(option.checked, String(!enabled), label);
    await b.move([center(option.box)[0], center(state.opener.box)[1] + 10]);
    await delay(90);
    await b.click(center(option.box));
    await pace();
    const updated = (await ui()).menus.flatMap(m => m.items).find(i => i.label === label);
    assert.equal(updated?.checked, String(enabled), 'Check actions retain the menu and update in place');
    await dismiss();
    await dismiss();
  }

  async function undo(expected) {
    await b.key('z', 'KeyZ', mod);
    await until(async () => JSON.stringify(await read()) === JSON.stringify(expected),
      'one Undo restores the dragged Rectangle');
  }

  async function landY(relative) {
    const dest = [mouse[0], mouse[1] + left.Y + relative - initial.Y];
    await b.drag(mouse, dest);
    const result = await position('second Rectangle after drag');
    await undo(initial);
    return { intendedDeltaFromTarget: relative, actualDeltaFromTarget: result.Y - left.Y };
  }

  const off = await landY(2);
  assert.equal(off.actualDeltaFromTarget, 2);
  await toggle('Snap to objects', true);
  const objectResults = [];
  for (const distance of [-7, -6, -5, -4.75, -4.5, -4.25, -4, -3, -2, -1, 1, 2, 3, 4, 4.25, 4.5, 4.75, 5, 6, 7, 8]) {
    objectResults.push(await landY(distance));
  }
  await shot('object-snap-restored');
  await toggle('Snap to objects', false);

  async function field(name, value) {
    const box = (await ui()).fieldBoxes[name];
    assert(box, 'real Inspector ' + name + ' field');
    await b.click(center(box));
    await b.key('a', 'KeyA', mod);
    await b.cdp('Input.insertText', { text: String(value) });
    await b.key('Enter');
    await pace();
    await until(async () => (await read())?.[name] === value, `exact edited ${name}`);
  }
  await field('X', initial.X + 0.25);
  const fractional = await position('fractional authored X');
  assert.equal(fractional.X, initial.X + 0.25);

  async function landX() {
    await b.drag(mouse, [mouse[0] + 13, mouse[1] + 7]);
    const result = await position('fractional Rectangle after drag');
    await undo(fractional);
    return result;
  }
  const pixelOff = await landX();
  await toggle('Snap to pixel grid', true);
  const pixelOn = await landX();
  await toggle('Snap to pixel grid', false);

  let resize = null;
  if (process.env.OPENPENCIL_R129_RESIZE === '1') {
    // Leave room for the end of the resize pointer track before the rail.
    if (w < 1000) await field('X', fractional.X - 23);
    await field('W', fractional.W + 0.25);
    await field('H', fractional.H + 0.25);
    const basis = await position('fractional resize dimensions');
    const corner = [start[0] + basis.X - initial.X + basis.W, start[1] + basis.H];
    const resizeCorner = async () => {
      await b.drag(corner, [corner[0] + 11, corner[1] + 8]);
      const next = await position('real resize');
      assert(next.W > basis.W + 9 && next.H > basis.H + 6, 'bottom-right resize grows both dimensions');
      await undo(basis);
      return next;
    };
    const off = await resizeCorner();
    await toggle('Snap to pixel grid', true);
    const on = await resizeCorner();
    await toggle('Snap to pixel grid', false);
    resize = { source: basis, pointer: [11, 8], off, on };
  }
  return { zoom, first: left, second: initial, objectOff: off, objectOn: objectResults,
    pixel: { source: fractional, pointer: [13, 7], off: pixelOff, on: pixelOn }, resize };
}
