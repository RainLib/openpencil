// Read an existing split package, existing daemon and synthetic fixtures.
// Own only the new evidence directory and temporary daemon/browser lifetimes.
import assert from 'node:assert/strict';
import {mkdir, writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {withDaemon} from '../r60-slides-rail/harness.mjs';
import {pathsForRun} from './inputs.mjs';
import {
  armStorageFailure, audit, dropFile, focusCanvas, leaseCounts, localSave, mount,
  networkProof, openPicker, paste, shot, takeOffline,
} from './browser.mjs';

const seed = fileURLToPath(new URL('../r141-prototype-canvas-reference/two-screen.op', import.meta.url));
const seedLayer = 'A';
const ordinaryLayer = 'Ordinary replay rectangle';
const ordinary = {
  version: '1', name: 'Ordinary replay document',
  children: [{type: 'rectangle', id: 'r231-ordinary', name: ordinaryLayer,
    x: 10, y: 20, width: 100, height: 50}],
};
const emptyLease = {records: 0, manifests: 0};
const asJson = value => JSON.stringify(value, null, 2) + '\n';

function authored({editorMeta: _metadata, ...content}) {
  // Viewport and editor preferences are not authored document fields.
  return content;
}

function preserve(saved, expected) {
  assert.equal(saved.doc.editorMeta?.preserveAuthoredGeometry, true);
  assert.deepEqual(authored(saved.doc), expected);
  return {downloadSha256: saved.sha256, preserve: true, exactAuthoredDocument: true};
}

async function cleared(ui) {
  return until(async () => {
    const state = await leaseCounts(ui);
    return state.records === 0 && state.manifests === 0 && emptyLease;
  }, 'temporary Worker lease released', 12000);
}

async function workerCommitted(ui) {
  const report = await audit(ui);
  assert(report.workers === 1 && report.blockedWorkers === 0 && report.workerBlob);
  assert.deepEqual(report.notices, [{instantiated: true}, {ok: true, pages: 1, small: true}]);
  assert.equal(report.warningCount, 0, 'direct Preserve warning parity');
  assert.deepEqual(await counts(ui), [1, 0]);
  return {blobWorker: true, smallCommitReceipt: true, workerInstances: 1, mainInstances: 0, warnings: 0};
}

async function counts(ui) {
  const {workerInstances, mainInstances} = await ui.status();
  return [workerInstances, mainInstances];
}

const allIds = nodes => nodes.flatMap(node => [node.id, ...allIds(node.children ?? [])]);

function checkPastes(baseline, pasted) {
  const original = baseline.pages[0].children;
  const extra = pasted.pages[0].children.slice(original.length);
  assert.deepEqual(extra.map(node => node.name), ['Box', 'Two']);
  const used = new Set([...allIds(baseline.children ?? []),
    ...baseline.pages.flatMap(page => allIds(page.children))]);
  for (const node of extra) {
    assert.equal(node.type, 'rectangle');
    assert(node.id && node.id !== 'fig_1' && !used.has(node.id));
    assert.equal(node.width, 100);
    assert.equal(node.height, 50);
    assert(Number.isFinite(node.x) && Number.isFinite(node.y));
    used.add(node.id);
  }
  // This is an exact comparison of every other authored field, including
  // the second page. Paste intentionally centres rather than preserving x/y.
  const expected = structuredClone(baseline);
  expected.pages[0].children.push(...extra);
  assert.deepEqual(pasted, expected);
  expected.pages[0].children.pop();
  return expected;
}

async function run(lab) {
  await mkdir(lab.out); // Deliberately reject even an empty existing directory.
  process.env.OPENPENCIL_REPLAY_DAEMON = lab.server;
  process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER = '0';
  const ordinaryFile = join(lab.out, 'ordinary.op');
  await writeFile(ordinaryFile, asJson(ordinary), {flag: 'wx'});
  const receipt = {
    codec: lab.bundle.descriptor,
    artifactSha256: lab.bundle.hashes,
    daemonSha256: lab.daemonSha,
    fixturesSha256: lab.source.hashes,
    lanes: {},
  };
  const lane = async (name, mode, use, dependency = true) => {
    if (!dependency) {
      receipt.lanes[name] = {result: 'blocked', check: 'requires picker Save bytes'};
      console.log(name + ' blocked at picker Save');
      return;
    }
    const dir = join(lab.out, name);
    let check = 'create lane directory';
    let evidence;
    const step = label => { check = label; };
    try {
      await mkdir(dir);
      step('start disposable daemon and Chromium');
      await withDaemon(lab.bundle.root, false, (base, _file, _scratch, disconnect) => withChrome(async browser => {
        step('start guarded browser navigation');
        const ui = await mount(browser, base, lab, mode, seedLayer, step);
        evidence = {
          readyBeforeUse: ui.boot.state === 'ready',
          preparedWasmBytes: ui.boot.preparedWasmBytes,
          bootInstances: [ui.boot.workerInstances, ui.boot.mainInstances],
          ...await use({ui, base, dir, step, disconnect}),
        };
      }), seed, undefined, {quiet: true});
      receipt.lanes[name] = {result: 'pass', ...evidence};
      console.log(name + ' passed');
    } catch (error) {
      // Controlled labels only. Browser, daemon, drop and clipboard payloads
      // never appear in stdout, stderr, or the receipt.
      receipt.lanes[name] = {result: 'fail', check,
        failure: error?.name === 'AssertionError' ? 'assertion' : 'runtime'};
      console.error(name + ' failed at ' + check);
    }
  };

  let downloaded;
  await lane('picker', 'worker', async ({ui, dir, step}) => {
    step('real modal and native Figma chooser');
    const input = await openPicker(ui, lab.source.plain, 'figma');
    step('import installed with committed Worker receipt');
    await ui.find('Box', 'treeitem');
    const worker = await workerCommitted(ui);
    const released = await cleared(ui);
    step('local Save as with exact Preserve output');
    const saved = await localSave(ui, join(dir, 'save'));
    const save = preserve(saved, lab.source.expected);
    const network = networkProof(ui);
    await shot(ui, join(dir, 'after.png'));
    downloaded = saved.file;
    return {input, worker, released, save, network};
  });

  await lane('cold-open', 'worker', async ({ui, dir, step}) => {
    step('actual ordinary Open in second daemon and fresh Chrome profile');
    const input = await openPicker(ui, downloaded, 'op');
    await ui.find('Box', 'treeitem');
    step('cold document saved with identical authored contents and Preserve');
    assert.deepEqual(await counts(ui), [0, 0], 'ordinary Open is independent of instantiation');
    const save = preserve(await localSave(ui, join(dir, 'save')), lab.source.expected);
    await shot(ui, join(dir, 'after.png'));
    return {input, save, network: networkProof(ui)};
  }, Boolean(downloaded));

  await lane('offline-drop', 'worker', async ({ui, dir, step, disconnect}) => {
    step('ready before first Figma operation and deny network');
    await takeOffline(ui, disconnect);
    step('trusted Figma file drop and Worker/IndexedDB install without network');
    const input = await dropFile(ui, lab.source.plain);
    await ui.find('Box', 'treeitem');
    const worker = await workerCommitted(ui);
    const released = await cleared(ui);
    step('offline Save as with exact Preserve output');
    const save = preserve(await localSave(ui, join(dir, 'save')), lab.source.expected);
    await shot(ui, join(dir, 'after.png'));
    return {input, worker, released, save, network: networkProof(ui, true)};
  });

  for (const fault of ['worker-blocked', 'storage-version']) {
    await lane(fault, fault, async ({ui, dir, step, disconnect}) => {
      if (fault === 'storage-version') {
        step('real IndexedDB version mismatch in isolated origin');
        assert.equal(await armStorageFailure(ui), 2);
      }
      step('ready, offline, trusted ZIP-wrapped Figma file drop');
      await takeOffline(ui, disconnect);
      const input = await dropFile(ui, lab.source.zipped);
      step('failed Worker path used exactly one prepared main-thread instance');
      await ui.find('Box', 'treeitem');
      const probe = await audit(ui);
      const constructorBlocked = fault === 'worker-blocked';
      assert.equal(probe.blockedWorkers, Number(constructorBlocked));
      assert.equal(probe.workers, Number(!constructorBlocked));
      assert(!probe.notices.some(notice => notice.ok === true));
      assert.equal(probe.warningCount, 0);
      // Storage may fail after the codec has instantiated inside the Worker.
      // Require a failed receipt, not a particular start-vs-open ordering.
      if (!constructorBlocked) assert(probe.notices.some(notice => notice.ok === false));
      const [workerInstances, mainInstances] = await counts(ui);
      assert.equal(mainInstances, 1);
      if (constructorBlocked) assert.equal(workerInstances, 0);
      step('ZIP fallback Save as with exact Preserve output');
      const save = preserve(await localSave(ui, join(dir, 'save')), {
        ...lab.source.expected, name: 'fixture-zipped',
      });
      return {input, fault, workerInstances, mainInstances, warnings: 0,
        save, network: networkProof(ui, true)};
    });
  }

  await lane('offline-paste', 'paste', async ({ui, base, dir, step, disconnect}) => {
    step('save baseline and go offline before any Figma use');
    const baseline = authored((await localSave(ui, join(dir, 'baseline'))).doc);
    assert.deepEqual(baseline.pages.map(page => page.id), ['r141-page-a', 'r141-page-b']);
    assert.equal(baseline.pages[0].children[0].id, 'r141-screen-a');
    await takeOffline(ui, disconnect);
    await focusCanvas(ui);
    step('two trusted HTML pastes entered while the first codec init is held');
    const events = [await paste(ui, base, lab.source.clip.first, 'first')];
    await until(async () => (await audit(ui)).mainHeld === 1, 'first Figma paste awaits codec');
    events.push(await paste(ui, base, lab.source.clip.second, 'second'));
    assert.deepEqual(await counts(ui), [0, 0]);
    await ui.b.js('window.r231Replay.releaseMain(); true');
    step('both real pastes installed in order, with fresh IDs and no other edits');
    await ui.find('Box', 'treeitem');
    await ui.find('Two', 'treeitem');
    assert.deepEqual(await counts(ui), [0, 1]);
    const both = await localSave(ui, join(dir, 'both'));
    const afterOneUndo = checkPastes(baseline, authored(both.doc));
    await shot(ui, join(dir, 'both.png'));
    step('recognized malformed HTML was swallowed without adding an Undo');
    await focusCanvas(ui);
    events.push(await paste(ui, base, lab.source.clip.malformed, 'malformed'));
    await ui.b.stable();
    const unchanged = await localSave(ui, join(dir, 'malformed'));
    assert.deepEqual(authored(unchanged.doc), authored(both.doc));
    step('one trusted Undo removed only the later paste');
    await focusCanvas(ui);
    await ui.b.key('z', 'KeyZ', ui.mod);
    await until(async () => !await ui.lookup('Two', 'treeitem'), 'latest paste removed by a single Undo');
    await ui.find('Box', 'treeitem');
    const undone = await localSave(ui, join(dir, 'undo'));
    assert.deepEqual(authored(undone.doc), afterOneUndo);
    assert.deepEqual((await audit(ui)).input.filter(event => event.type === 'paste')
      .map(event => [event.fixture, event.trusted]),
    [['first', true], ['second', true], ['malformed', true]]);
    await shot(ui, join(dir, 'undo.png'));
    return {events, orderedNames: ['Box', 'Two'], separateUndo: true, malformedSwallowed: true,
      downloadSha256: both.sha256, afterUndoSha256: undone.sha256, network: networkProof(ui, true)};
  });

  await lane('stale-drop', 'stale', async ({ui, dir, step}) => {
    step('hold delivery of the real committed Figma lease');
    const oldInput = await dropFile(ui, lab.source.plain);
    await until(async () => (await audit(ui)).staleHeld === 1, 'committed synthetic Blob is held');
    const worker = await workerCommitted(ui);
    const held = await leaseCounts(ui);
    assert(held.manifests === 1 && held.records >= 3);
    assert(!await ui.lookup('Box', 'treeitem'));
    step('replace document by trusted ordinary drop before old delivery');
    const replacement = await dropFile(ui, ordinaryFile);
    await ui.find(ordinaryLayer, 'treeitem');
    step('release old result, wait for cancellation cleanup and Save only replacement');
    await ui.b.js('window.r231Replay.releaseStale(); true');
    await until(async () => (await audit(ui)).staleReleased === 1, 'old Blob result released');
    const released = await cleared(ui);
    await ui.b.stable();
    assert(!await ui.lookup('Box', 'treeitem'));
    const saved = await localSave(ui, join(dir, 'save'));
    assert.deepEqual(authored(saved.doc), ordinary);
    assert.deepEqual(await counts(ui), [1, 0], 'no stale fallback');
    return {oldInput, worker, held, replacement, released, staleDiscarded: true,
      downloadSha256: saved.sha256, network: networkProof(ui)};
  });

  await lane('prep-blocked-open', 'prep-blocked', async ({ui, dir, step}) => {
    step('ordinary File Open while companion preparation unavailable');
    const input = await openPicker(ui, ordinaryFile, 'op');
    await ui.find(ordinaryLayer, 'treeitem');
    const saved = await localSave(ui, join(dir, 'save'));
    assert.deepEqual(authored(saved.doc), ordinary);
    assert.equal((await ui.status()).state, 'unavailable');
    assert.deepEqual(await counts(ui), [0, 0]);
    const network = networkProof(ui);
    assert(network.blockedCodec >= 1);
    return {input, downloadSha256: saved.sha256, network};
  });

  await writeFile(join(lab.out, 'receipt.json'), asJson(receipt), {flag: 'wx'});
  if (Object.values(receipt.lanes).some(row => row.result !== 'pass')) process.exitCode = 1;
}

let phase = 'pin input package, daemon and synthetic fixtures';
try {
  const lab = await pathsForRun(process.argv.slice(2));
  phase = 'write new evidence directory and receipt';
  await run(lab);
} catch {
  console.error('Figma replay could not ' + phase);
  console.error('Usage: node docs/testing/r231-figma-codec/replay.mjs PACKAGE DAEMON SYNTHETIC_FIXTURES NEW_OUTPUT');
  process.exitCode = 1;
}
