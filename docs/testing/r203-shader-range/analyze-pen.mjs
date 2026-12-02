import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';

const paths = process.argv.slice(2);
assert.equal(paths.length, 2, 'Pass fresh wide and compact replay receipts');
const result = [];
for (const path of paths) {
  const {lane, view, browser, scrub, clipboard, network, complete} = JSON.parse(await readFile(path,'utf8'));
  assert.equal(complete, true);
  assert.equal(network.serviceOrProviderResponses, 0);
  const {sha256, metadata, initial, cases, held, double, tab, persisted} = scrub;
  const predict = (label, offset, inset, stops) => {
    const [min,max] = metadata[label].range;
    const width = initial[label].track[2];
    const fraction = Math.min(1,Math.max(0,(offset-inset)/(width-2*inset)));
    const t = stops ? Math.round(fraction*stops)/stops : fraction;
    return (min+t*(max-min)).toFixed(label === 'Rows' ? 0 : 2);
  };
  const residual = (inset, stops) => Object.entries(cases)
    .flatMap(([label, samples]) => samples.filter(([x, seen]) => predict(label,x,inset,stops) !== seen))
    .length;
  assert(Object.values(initial).every(el => el.track[2] === 238 && el.leftInset === 8));
  const mismatchCounts = {
    affineNoInset:residual(0,0),
    affine8pxInset:residual(8,0),
    stopped7pxInset:residual(7,100),
    stopped8pxInset:residual(8,100),
    stopped9pxInset:residual(9,100),
  };
  assert.equal(mismatchCounts.stopped8pxInset, 0);
  assert(Object.values(mismatchCounts).filter(n => n === 0).length === 1);
  assert.deepEqual(held['left-left'].values, ['45','98','111','140','140']);
  assert.deepEqual(held['none-left'].values, ['45','45','45','45','45']);
  assert.deepEqual(held['none-none'].values, ['45','45','45','45','45']);
  assert.deepEqual(held['left-none'].values, ['45','98','98','98','98']);
  const observed = steps => steps.events
    .filter(([type,,buttons]) => type.includes('capture') || type !== 'pointermove' || buttons === 1);
  assert(observed(held['left-left']).some(([type]) => type === 'gotpointercapture'));
  assert(observed(held['none-left']).some(([type,,buttons]) => type === 'lostpointercapture' && buttons === 1));
  const number = [double.afterTrack,double.first,double.second].map(s => [s.displayed,s.focused]);
  assert.deepEqual(number,[['111',false],['111',true],['111',true]]);
  assert(double.events.some(([type,,,detail,,,tag,label]) => type === 'dblclick' && detail === 2 && tag === 'INPUT' && label === 'Rows'));
  assert.deepEqual(tab,{label:'Key',value:'1.00'});
  const asset = network.responses.filter(r => r.path.endsWith('/ascii-echo.glsl'));
  assert.equal(asset.length,1);
  assert.equal(asset[0].status,200);
  result.push({lane, view, browser, sha256, metadata, initial, cases, mismatchCounts,
    held:Object.fromEntries(Object.entries(held).map(([name, sample]) => [name,{values:sample.values,events:observed(sample)}])),
    double:{number,events:double.events.filter(([type]) => type === 'mousedown' || type === 'dblclick')},
    tab, serializedValue:persisted ?? clipboard['range-rows'], officialGlSlResponse:asset[0], serviceResponses:0});
}
assert.deepEqual(result.map(r => r.lane), ['wide','compact']);
// Event and coordinate tuples remain readable without one JSON line per atom.
process.stdout.write(JSON.stringify(result,null,2)
  .replace(/\[\n(?: +(?:-?\d+(?:\.\d+)?|"[^"\n]*"|true|false|null),?\n)+ +\]/g,
    tuple => JSON.stringify(JSON.parse(tuple)))+'\n');
