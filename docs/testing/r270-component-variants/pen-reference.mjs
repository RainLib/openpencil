// Reproduce public component-property controls in a disposable Pen document.
import assert from 'node:assert/strict';
import {mkdir, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';

const out = resolve(process.argv[2] ?? 'target/pen-alignment-workspace/r270-reference');
await mkdir(out, {recursive:true});
const view = [1298, 1029, 2];
const report = {view, theme:'dark', reference:'https://app.pen.dev/', copyPolicy:'No account, personal document or external clipboard.'};

const target = (predicate, query = 'button') => `(() => {
  const found = [...document.querySelectorAll(${JSON.stringify(query)})].find(e => {
    const r = e.getBoundingClientRect();
    return r.width>0 && r.height>0 && r.x>=0 && r.y>=0 && r.x+r.width<=innerWidth && (${predicate});
  });
  if (!found) return null;
  const r = found.getBoundingClientRect();
  return [r.x,r.y,r.width,r.height];
})()`;
const center = ([x,y,w,h]) => [x+w/2,y+h/2];
const body = `document.body?.innerText || ''`;
const choices = `Array.from(document.querySelectorAll('[role=option]')).filter(e=>e.getBoundingClientRect().width>0)
  .map(e=>({label:e.textContent.trim(),selected:e.getAttribute('aria-selected')==='true'}))`;

function whiteRuns(png) {
  const y = 390;
  let count = 0, wasWhite = false;
  for (let x=378; x<=735; ++x) {
    const white = screenPngPixel(png, x * view[2], y * view[2]);
    if (white && !wasWhite) ++count;
    wasWhite = white;
  }
  return count;
}
function screenPngPixel(png, x, y) {
  const [r,g,b] = png.pixel(x,y);
  return r>=248 && g>=248 && b>=248;
}

await withChrome(async b => {
  const waitBox = (expr, message) => until(() => b.js(expr), message, 10000);
  const click = async (expr, message) => {
    const bounds = await waitBox(expr, message);
    await b.click(center(bounds));
    return bounds;
  };
  const text = value => target(`e.textContent.trim()===${JSON.stringify(value)}`);
  const byLabel = value => target(`e.getAttribute('aria-label')===${JSON.stringify(value)}`);
  const field = value => target(`r.x>1050&&e.value===${JSON.stringify(value)}`, 'input');
  const snapshot = async name => {
    await b.stable();
    const data = Buffer.from(await b.shot(), 'base64');
    await writeFile(join(out, name + '.png'), data);
    return screenPng(data);
  };
  await b.size(...view);
  await b.cdp('Page.navigate', {url:report.reference});
  await until(() => b.js(`(${body}).includes('Sign In')&&!!document.querySelector('canvas')`),
    'signed-out blank scratch canvas', 25000);
  await click(byLabel('Frame'), 'Frame tool');
  await b.drag([398,356],[540,423]);
  await click(text('Create Component'), 'Create Component');
  await click(text('Create Variants'), 'Create Variants');
  await until(() => b.js(`Array.from(document.querySelectorAll('[role=combobox]')).some(e=>e.textContent.trim()==='Frame 1-2')`),
    'newly duplicated member selected', 10000);
  report.initialWhiteFrames = whiteRuns(await snapshot('pen-new-member'));
  assert.equal(report.initialWhiteFrames, 2);

  // The frame was drawn at 100% in a fresh document. The group's canvas
  // label is at the top-left of the two member boards.
  await b.click([418,320]);
  await waitBox(field('variant'), 'selected variant set');
  const add = target(`r.x>1200 && e.parentElement?.textContent.trim()==='Variant properties'`);
  report.addProperty = await click(add, 'Add property');
  const raw = await waitBox(field('property'), 'one new property');
  await b.click(center(raw));
  const mod = await b.js('navigator.platform.includes("Mac")?4:2');
  await b.key('a','KeyA',mod);
  await b.cdp('Input.insertText',{text:'Size'});
  await b.key('Enter');
  const named = await waitBox(field('Size'), 'renamed property');
  report.propertyField = named;
  report.afterPropertyWhiteFrames = whiteRuns(await snapshot('pen-property-added'));
  assert.equal(report.afterPropertyWhiteFrames, 2);

  const addValue = target(`r.x>1248 && Math.abs(r.y-${named[1]})<1`);
  report.addValue = await click(addValue, 'Add value');
  report.valueField = await waitBox(field('value-2'), 'new value in tree');
  report.afterValueWhiteFrames = whiteRuns(await snapshot('pen-value-added'));
  assert.equal(report.afterValueWhiteFrames, 2);

  await b.click([628,385]);
  await until(() => b.js(`document.querySelector('[aria-label="Size"][role=combobox]')?.textContent.trim()==='Any'`),
    'new axis defaults to Any for the member', 10000);
  report.memberSelector = await click(byLabel('Size'), 'member Size');
  report.options = await until(() => b.js(`(${choices}).length===3?(${choices}):null`), 'actual Size list', 10000);
  assert.deepEqual(report.options,[{label:'Any',selected:true},{label:'value',selected:false},{label:'value-2',selected:false}]);
  await snapshot('pen-any-menu');
  await click(target(`e.textContent.trim()==='value-2'`,'[role=option]'), 'choose exact value');
  await until(() => b.js(`document.querySelector('[aria-label="Size"][role=combobox]')?.textContent.trim()==='value-2'`),
    'member accepted exact value', 10000);
  await b.click([466,386]);
  report.siblingUntouched = await until(() => b.js(`document.querySelector('[aria-label="Size"][role=combobox]')?.textContent.trim()==='Any'`),
    'other member retains Any', 10000);
});
await writeFile(join(out,'reference.json'),JSON.stringify(report,null,2)+'\n');
console.log('Pen reference confirmed concrete property rows and Any, with no new member after Add property/value');
