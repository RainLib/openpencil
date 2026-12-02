// Exercise the real native still exporter from the shipped daemon entry.
import assert from 'node:assert/strict';
import {mkdir, readFile, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {screenPng} from '../../../../tools/replay-editor-pixels.mjs';
import {digest, pullAuthoredDocument, withAuthoredProject} from './with-project.mjs';

const [pkg, desktop, output] = process.argv.slice(2);
assert.ok(pkg && desktop && output, 'Usage: node replay-still.mjs BUNDLE DESKTOP OUTPUT');
const out = resolve(output);
await mkdir(out, {recursive: true});

function rgba(png, x, y) {
  return [...png.pixel(x, y), png.alpha(x, y)];
}

function matches(actual, expected, message) {
  assert.ok(actual.length === 4 && expected.every((v, i) => Math.abs(v - actual[i]) <= 1),
    message + ' got ' + actual + ', expected ' + expected);
}

await withAuthoredProject(desktop, pkg, async project => {
  const {base, file} = project;
  const original = await readFile(file);
  const before = await pullAuthoredDocument(project);
  const receipt = [];
  for (const scale of [1, 2]) {
    for (const selected of [false, true]) {
      const body = {format: 'png', scale, ...(selected ? {selectedNodeId: 'cut'} : {})};
      const response = await fetch(base + '/api/export/raster', {
        method: 'POST', headers: {origin: base, 'content-type': 'application/json'},
        body: JSON.stringify(body), signal: AbortSignal.timeout(15_000),
      });
      const archive = await response.json();
      assert.equal(response.status, 200, archive.error);
      assert.equal(archive.ok, true);
      assert.equal(archive.mime, 'image/png');
      const name = `${selected ? 'receiver' : 'page'}-${scale}x.png`;
      const bytes = Buffer.from(archive.dataBase64, 'base64');
      await writeFile(join(out, name), bytes);
      const image = screenPng(archive.dataBase64);
      const bounds = [image.width, image.height];
      assert.deepEqual(bounds, (selected ? [82, 44] : [420, 280]).map(n => n * scale));
      const [originX, originY] = selected ? [82, 100] : [0, 0];
      const at = (x, y) => rgba(image, (x - originX) * scale, (y - originY) * scale);
      const samples = {padded: at(90, 122), inside: at(109, 122), empty: at(108, 105)};
      matches(samples.padded, [255, 51, 191, 255], 'outside receiver');
      matches(samples.inside, [255, 51, 191, 255], 'inside receiver');
      matches(samples.empty, selected ? [0, 0, 0, 0] : [16, 21, 35, 255], 'empty Object');
      receipt.push({name, scale, bounds, samples, sha256: digest(bytes)});
    }
  }
  const after = await pullAuthoredDocument(project);
  assert.deepEqual(after.document, before.document);
  assert.equal(after.version, before.version);
  assert.deepEqual(await readFile(file), original);
  await writeFile(join(out, 'still-receipt.json'), JSON.stringify(receipt, null, 2) + '\n');
});
console.log('The native host exported the same .pen page and isolated node at 1× and 2× without mutating the file.');
