import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {join} from 'node:path';

const root = process.argv[2];
assert(root, 'Pass the authoritative R204 receipts directory');
const inputs = {
  wide: [1298, 900, 818, 741, 713, 439],
  compact: [820, 760, 340, 603, 235, 301],
};
for (const [lane, [w, h, sx, sy, x, y]] of Object.entries(inputs)) {
  const {view, colors, network, model, complete} =
    JSON.parse(await readFile(join(root, lane+'-receipt.json'),'utf8'));
  assert(complete);
  assert.deepEqual(view,[w,h,2]);
  assert.equal(network.serviceOrProviderResponses,0);
  assert.equal(network.responsesDuringOfflineControls,0);
  const {ink,paper} = colors;
  assert.deepEqual(ink.click.control.box,[sx,sy,16,16]);
  assert.deepEqual(ink.popup.dialog.box,[x,y,226,298]);
  assert.equal(x + 113,sx + 8);
  assert.equal(y + 298 + 4,sy);
  assert.deepEqual(ink.popup.picker.box,[x+13,y+13,200,178]);
  assert.deepEqual(ink.popup.hue.box,[x+13,y+197,200,16]);
  assert.deepEqual(ink.popup.pipette.box,[x+13,y+225,24,24]);
  assert.deepEqual(ink.popup.format.box,[x+43,y+225,60,24]);
  assert.equal(ink.popup.overlapHit,true);
  assert.equal(ink.popup.shaderInOverlapStack,true);
  assert.deepEqual(ink.popup.channels.map(c=>c.value),['87','247','255']);
  assert.deepEqual(ink.formats,['RGBA','HEX','CSS','HSL']);
  assert.deepEqual(ink.formatEscape,{shaderOpen:true,popup:false});
  assert.deepEqual(ink.draft,{channel:'30',swatchHex:'57F7FF'});
  // Blue is the maximum for the typed triplet. With hue rounded to 182
  // degrees and saturation rounded to 88%, convert back to RGB.
  const hue = Math.round(240 + 60 * (30 - 247) / (255 - 30));
  const sat = Math.round(100 * (255 - 30) / 255) / 100;
  const expected = [1 - sat, 1 - sat * (hue - 180) / 60, 1]
    .map(c => Math.round(255*c));
  assert.deepEqual(ink.commit.channels.map(Number),expected);
  assert.equal(model['ink-edit'].effect.uniforms.u_ink,'#1ff8ff');
  assert.equal(model['ink-undo'].effect.uniforms.u_ink,'#57f7ffff');
  assert.deepEqual(model['ink-undo'].effect,model['paper-toggle'].effect);
  assert.equal(paper.afterToggle.shaderOpen,true);
  console.log(lane, `bounds and scope verified, RGBA normalizes to ${expected.join('/')}`);
}
