// Replay a supported authored .pen through the real file-bound Web product.
import assert from 'node:assert/strict';
import {mkdir, readFile, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {until, withChrome} from '../../../../tools/replay-layer-tree-browser.mjs';
import {guardNetwork, localBoot} from '../../r118-model-picker/network.mjs';
import {assertAuthoredCut, measureAuthoredCut} from './measure.mjs';
import {digest, pullAuthoredDocument, withAuthoredProject} from './with-project.mjs';

const [pkgArg, serverArg, outArg, option] = process.argv.slice(2);
assert.ok(pkgArg && serverArg && outArg && [undefined, '--canvas-play'].includes(option),
  'Usage: node replay.mjs BUNDLE WEB_SERVER OUTPUT [--canvas-play]');
const canvasPlay = option === '--canvas-play';
const width = 1280, height = 1130;
const pkg = resolve(pkgArg), server = resolve(serverArg), out = resolve(outArg);
const editorHash = digest(await readFile(join(pkg, 'op_host_web_bg.wasm')));
await mkdir(out, {recursive: true});

// The old fallback can match the original pink color in an unguarded
// shader. Encode the actual virtual Object extent in the green channel.
function playCut(source) {
  return source.replace('gl_FragColor = vec4(throughPrior, 0.2, 0.75, src.a);', `
    ivec2 extent = textureSize(previousCut, 0);
    float mark = extent.x == 32 && extent.y == 22 ? 0.5
      : extent.x == 64 && extent.y == 44 ? 0.2
      : extent.x == 128 && extent.y == 88 ? 1.0 : 0.0;
    if (viewportSize.x != 64.0 || viewportSize.y != 44.0) { mark = 0.0; }
    gl_FragColor = vec4(throughPrior, mark, 0.75, src.a);
  `);
}

async function playAtNonUnitZoom(browser, dpr) {
  const isPlaying = () => browser.js(`Boolean(document.querySelector('[aria-label="Exit preview"]'))`);
  const capture = async () => {
    await browser.stable();
    const png = await browser.shot();
    try { return {png, measured: measureAuthoredCut(png)}; }
    catch { return null; }
  };
  const zoom = ({measured}) => measured.devicePixelsPerDocumentUnit[0] / dpr;

  await browser.key('Enter', 'Enter', 2); // Ctrl+Enter, the normal Play shortcut.
  await until(isPlaying, 'ordinary Play controls');
  await browser.click([width / 2 + 72, 22]); // Canvas segment of the device switcher.
  let after = await until(capture, 'Canvas landmarks');
  for (let i = 0; i < 8 && zoom(after) >= 0.48; ++i) {
    const before = zoom(after);
    await browser.cdp('Input.dispatchMouseEvent', {
      type: 'mouseWheel', x: width / 2, y: height / 2, deltaX: 0, deltaY: 110,
    });
    after = await until(async () => {
      const frame = await capture();
      return frame && zoom(frame) < before - 0.025 ? frame : null;
    }, 'Canvas camera zoom changed');
  }
  assert.ok(zoom(after) > 0.30 && zoom(after) < 0.48, 'Play reached half-density zoom');
  await writeFile(join(out, `web-canvas-play-${dpr}x.png`), Buffer.from(after.png, 'base64'));
  await writeFile(join(out, `web-canvas-play-${dpr}x.json`), JSON.stringify({
    editorHash, dpr, zoom: zoom(after), ...after.measured,
  }, null, 2) + '\n');
  // The mounted product uses a 2× painter floor even on the 1× display.
  assertAuthoredCut(after.measured, 51);
  await browser.key('Escape');
  await until(async () => !(await isPlaying()), 'Play exit to the editor');
  return (await until(capture, 'restored editor landmarks')).measured;
}

await withAuthoredProject(server, pkg, async project => {
  const {base} = project;
  const response = await fetch(base + '/pkg/op_host_web_bg.wasm', {signal: AbortSignal.timeout(10_000)});
  assert.equal(response.status, 200);
  assert.equal(digest(Buffer.from(await response.arrayBuffer())), editorHash);
  for (const dpr of canvasPlay ? [1, 2] : [2]) await withChrome(async browser => {
    const guard = await guardNetwork(browser, localBoot(base));
    await browser.size(width, height, dpr);
    await browser.cdp('Page.navigate', {url: base + '/?locale=en-US&theme=dark'});
    await until(() => browser.js("document.documentElement.dataset.opSmoke === 'ok'"), 'the actual editor mounted', 20_000);
    await until(() => browser.events.some(e => e.method === 'Network.responseReceived'
      && e.params.response.url === base + '/api/mcp/document' && e.params.response.status === 200),
    'the real .pen document pull', 16_000);
    await pullAuthoredDocument(project);
    let measured, image;
    try {
      await until(async () => {
        await browser.stable();
        image = await browser.shot();
        try { measured = measureAuthoredCut(image); return measured; }
        catch { return false; }
      }, 'both authored landmarks painted', 10_000);
      const editorGreen = canvasPlay ? 255 : 51;
      assertAuthoredCut(measured, editorGreen);
      if (canvasPlay) {
        const restored = await playAtNonUnitZoom(browser, dpr);
        assertAuthoredCut(restored, editorGreen);
        for (const [i, scale] of restored.devicePixelsPerDocumentUnit.entries()) {
          assert.ok(Math.abs(scale - measured.devicePixelsPerDocumentUnit[i]) < 0.02,
            'Play must not change the editor camera zoom');
        }
      }
    } finally {
      const stem = canvasPlay ? `web-authored-cut-${dpr}x` : 'web-authored-cut';
      if (image) await writeFile(join(out, `${stem}.png`), Buffer.from(image, 'base64'));
      if (measured) await writeFile(join(out, `${stem}.json`),
        JSON.stringify({editorHash, ...measured}, null, 2) + '\n');
    }
    guard.result();
  });
}, canvasPlay ? playCut : undefined);
console.log(canvasPlay
  ? 'Mounted Canvas Play displayed both authored cuts and padded output at a changed zoom and DPR 1/2.'
  : 'Actual file-bound .pen materialized both shader siblings and displayed the padded earlier cut.');
