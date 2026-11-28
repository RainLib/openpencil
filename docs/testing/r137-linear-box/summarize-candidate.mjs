// Compact, path-independent receipt from the mounted release and Skia runs.
import assert from 'node:assert/strict';
import { writeFile } from 'node:fs/promises';
import { hashFile, here, json, sampledRgb } from './model.mjs';

const [browserPath, desktopPath, out] = process.argv.slice(2);
assert(browserPath && desktopPath && out, 'Usage: node summarize-candidate.mjs BROWSER_JSON NATIVE_JSON OUT_JSON');
const [web, skia, control] = await Promise.all([json(browserPath), json(desktopPath), json(here('control.json'))]);
assert.equal(web.mode, 'candidate');
assert.equal(skia.mode, 'candidate');
assert(!skia.liveNativeInput);
assert.equal(skia.browserReceiptSha256, await hashFile(browserPath));
assert.deepEqual(web.fixtureHashes, control.fixtureHashes);

const measure = (paths) => Object.fromEntries(Object.entries(paths).map(([id, shape]) => [id, {
  samples: shape.samples.length, maxChannelError: shape.modelMax, maxErrorWithPhysicalEndpoints: shape.physicalMax,
  ...(shape.selectedOutline ? { selectedOutline: shape.selectedOutline } : {}),
}]));
const receipt = { artifacts: { ...web.artifacts, desktop: skia.desktopSha256 }, fixtureHashes: web.fixtureHashes,
  controlSha256: await hashFile(here('control.json')), liveNativeInput: false, lanes: {} };
for (const name of ['wide', 'narrow']) {
  const lane = web.lanes[name];
  assert.deepEqual(lane.legacyRgb, control.browser[name].legacyRgb);
  const data = receipt.lanes[name] = { view: lane.view, chrome: lane.cases.normalized.opened.browser };
  for (const label of ['legacy', 'normalized']) {
    const { opened, bound, cold } = lane.cases[label];
    const desktop = skia.lanes[name][label];
    assert.equal(bound.saved.status, 200);
    assert.equal(desktop.savedSha256, bound.saved.sha256);
    assert.deepEqual(opened.authored, bound.authored);
    assert.deepEqual(cold.authored, bound.authored);
    assert.deepEqual(desktop.authored, bound.authored);
    const pixels = sampledRgb(opened.measured.paths);
    assert.deepEqual(sampledRgb(cold.measured.paths), pixels);
    if (label === 'legacy') assert.deepEqual(desktop.pixels, control.native[name].legacyRgb);
    data[label] = { saveHttp: bound.saved.status, savedSha256: bound.saved.sha256,
      selectedPathAfterSave: bound.saved.PathSelected, coldMatchesPicker: true,
      boxGeometryCount: bound.authored.filter(n => Object.hasOwn(n.fill, 'boxGeometry')).length,
      picker: measure(opened.measured.paths), bound: measure(bound.measured.paths), cold: measure(cold.measured.paths),
      desktop: { size: desktop.size, pngSha256: desktop.pngSha256, samples: measure(desktop.measured) },
      startPickerPngSha256: opened.measured.paths.start.pngSha256,
    };
  }
}
await writeFile(out, JSON.stringify(receipt, null, 2) + '\n');
