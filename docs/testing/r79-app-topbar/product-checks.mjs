// Candidate browser checks. Drive real pointer/keyboard input through the
// product, then read its existing accessibility mirror. No app state writes.
import assert from 'node:assert/strict';
import { join } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { waitFor } from '../r11-render-performance/cdp.mjs';
import { button, click, evaluate, key, move, shot } from '../r27-presentation/capture.mjs';
import { json } from '../r32-presentation-camera/capture.mjs';

export async function checkProduct(browser, out, [w, h], pointerAway, baseline = false) {
  const [fileX, fileW, importX, projectsX, gap1, gap2, divider] = baseline
    ? [12, 42, 90, 58, 56, 88, 136.5]
    : [13, 40, 55, 97, 54, 96, 133.5];
  const ev = js => evaluate(browser, js);
  const snap = () => ev(`({focus: document.activeElement?.dataset?.opA11yId ?? null,
    nodes: Object.fromEntries([...document.querySelectorAll('[data-op-a11y-id]')].map(e => {
      const r = e.dataset.opBounds?.split(',').map(Number);
      return [e.dataset.opA11yId, { name: e.getAttribute('aria-label'), role: e.getAttribute('role'),
        rect: r ? [r[0],r[1],r[2]-r[0],r[3]-r[1]] : null,
        expanded: e.getAttribute('aria-expanded'), disabled: e.getAttribute('aria-disabled'),
        pressed: e.getAttribute('aria-pressed') }];
    }))})`);
  const point = (x, y) => click(browser, x, y);
  const select = id => snap().then(s => s.nodes[id]);
  const waitNode = id => waitFor(() => select(id), `accessible control ${id}`);
  const waitGone = id => waitFor(async () => !(await select(id)), `control ${id} closes`);
  const file = '43540', fileMenu = '43541', projects = '43100', dashboard = '43101';
  const sidebar = '3010', inspector = '2010', play = '1021';
  const blankPoint = [Math.floor(.67 * w), 190];
  const result = { before: await snap(), gaps: [], keyboard: {} };

  async function throughTab(id) {
    await point(...blankPoint);
    for (let i = 0; i < 65; i++) {
      await key(browser, 'Tab');
      await sleep(18);
      if ((await snap()).focus === id) return i + 1;
    }
    assert.fail(`trusted Tab did not reach ${id}`);
  }

  function checkRest(state) {
    for (const [id, rect] of [
      [file, [fileX, 12, fileW, 28]], [projects, [projectsX, 12, 28, 28]],
      ['42100', [w - 112, 12, 28, 28]], [play, [w - 48, 12, 28, 28]],
    ]) {
      assert.deepEqual(state.nodes[id]?.rect, rect, `bounds for ${id}`);
      assert.notEqual(state.nodes[id].disabled, 'true', `enabled ${id}`);
    }
    assert.deepEqual(state.nodes['5000'].rect, [0, 0, w, 52]);
    assert.equal(state.nodes[file].expanded, 'false');
    assert.equal(state.nodes[projects].expanded, 'false');
    for (const [id, before] of Object.entries(result.before.nodes)) {
      if ([sidebar, '1000', '3000', '4000', '6000'].includes(id)) {
        assert.deepEqual(state.nodes[id]?.rect, before.rect, `untouched editor chrome ${id}`);
      }
    }
  }

  checkRest(result.before);
  assert(result.before.nodes[sidebar]?.rect[1] >= 52, 'Sidebar stays on its rail, not in the app row');
  assert(!result.before.nodes[inspector], 'blank editor has no selected Inspector');
  for (const x of [gap1, gap2, divider, 145]) {
    await point(x, 26);
    await pointerAway();
    await sleep(80);
    const negative = await snap();
    assert(!(negative.nodes[fileMenu] || negative.nodes[dashboard]), `title/gap at ${x} opened a surface`);
    checkRest(negative);
    result.gaps.push(x);
    await shot(browser, join(out, `gap-${x}.png`));
  }

  await point(fileX + 0.5, 26);
  await waitNode(fileMenu);
  result.pointerFile = await snap();
  assert.equal(result.pointerFile.nodes[file].expanded, 'true');
  for (const id of ['43563', '43564', '43565']) assert.equal(result.pointerFile.nodes[id]?.role, 'menuitem');
  await key(browser, 'Escape');
  await waitGone(fileMenu);
  result.keyboard.fileTabs = await throughTab(file);
  await shot(browser, join(out, 'file-focus.png'));
  await key(browser, 'Enter');
  await waitNode(fileMenu);
  await key(browser, 'Escape');
  await waitGone(fileMenu);
  result.keyboard.fileReturn = (await snap()).focus;
  assert.equal(result.keyboard.fileReturn, file);

  await point(importX + 20, 26);
  await sleep(260);
  result.import = await snap();
  assert(!(result.import.nodes[fileMenu] || result.import.nodes[dashboard]), 'Import must not route to File or Projects');
  await shot(browser, join(out, 'import-open.png')); // The canvas-only dropdown is asserted in pixels.
  await key(browser, 'Escape');
  await pointerAway();
  await sleep(240);
  checkRest(await snap());

  await point(projectsX + 14, 26);
  result.pointerProjects = await waitNode(dashboard);
  await key(browser, 'Escape');
  await waitGone(dashboard);
  result.keyboard.projectsTabs = await throughTab(projects);
  await shot(browser, join(out, 'projects-focus.png'));
  await key(browser, 'Enter');
  await waitNode(dashboard);
  await key(browser, 'Escape');
  await waitGone(dashboard);
  checkRest(await snap());

  // Make a real, disposable selection to check the Inspector anchor and
  // take a dirty-title screenshot. This does not save the scratch file.
  const { rect: [x, y, width, height] } = await waitNode('71002');
  await point(x + width / 2, y + height / 2);
  const a = [Math.floor(.56 * w), 310];
  const b = [a[0] + 60, a[1] + 44];
  await move(browser, ...a);
  await button(browser, ...a, true);
  for (let i = 1; i <= 4; i++) await move(browser, a[0] + 15 * i, a[1] + 11 * i, true);
  await button(browser, ...b, false);
  const selectedInspector = await waitNode(inspector);
  assert.deepEqual(selectedInspector.rect, [w - 46, 60, 24, 24]);
  await pointerAway();
  await sleep(250);
  result.selected = await snap();
  await shot(browser, join(out, 'dirty-selected.png'));
  await point(divider, 26);
  assert.deepEqual((await waitNode(inspector)).rect, selectedInspector.rect, 'title divider does not target the canvas');
  assert.equal((await select(sidebar)).pressed, result.before.nodes[sidebar].pressed, 'top row does not toggle Sidebar');
  await json(out, 'product-checks.json', result);
}
