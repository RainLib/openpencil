// Compact receipt from the actual frozen browser and native control runs.
import assert from 'node:assert/strict';
import { writeFile } from 'node:fs/promises';
import { frozenR134, hashFile, here, json, sampledRgb } from './model.mjs';

const [browserPath,nativePath,out]=process.argv.slice(2);
assert(browserPath&&nativePath&&out,'Usage: node summarize-control.mjs BROWSER_JSON NATIVE_JSON OUT_JSON');
const browser=await json(browserPath), native=await json(nativePath);
assert.equal(browser.mode,'frozen-r134');
assert.equal(browser.artifacts.wasm,frozenR134);
assert.equal(native.mode,browser.mode);
assert.equal(native.browserReceiptSha256,await hashFile(browserPath));
assert(!native.liveNativeInput);

const header={mode:browser.mode,artifacts:{...browser.artifacts,desktop:native.desktopSha256},
  fixtureHashes:browser.fixtureHashes,r135ReceiptSha256:await hashFile(here('../r135-gradient-handles/evidence.json'))};
const compact=(record)=>Object.entries(record).map(([key,value])=>`    "${key}": ${JSON.stringify(value)}`).join(',\n');
const web={}, skia={};
for(const lane of ['wide','narrow']) {
  const {view,legacyRgb,cases}=browser.lanes[lane];
  const {opened,bound,cold}=cases.legacy, dropped=cases.penDropsBox.opened;
  assert.equal(bound.saved.status,200);
  assert(bound.saved.PathSelected && opened.download.PathSelected && cold.download.PathSelected);
  assert.deepEqual(sampledRgb(dropped.measured.paths),legacyRgb);
  const stages={opened,bound,cold};
  web[lane]={view,chrome:opened.browser,legacyRgb,
    legacy:Array.from(Object.entries(stages),([id,step])=>({id,originDevice:step.measured.originDevice,
      loopbackPort:Number(new URL(step.origin).port),selectedOutline:Object.values(step.measured.paths).map(p=>p.selectedOutline),
      modelMax:Object.values(step.measured.paths).map(p=>p.modelMax)})),
    saveHttp:bound.saved.status,savedSha256:bound.saved.sha256,reopenedSha256:cold.download.sha256,
    startSelectedPngSha256:opened.measured.paths.start.pngSha256,
    penReadback:{loopbackPort:Number(new URL(dropped.origin).port),pickedSha256:dropped.download.sha256,
      boxGeometryFields:dropped.authored.filter(n=>Object.hasOwn(n.fill,'boxGeometry')).length,
      angles:dropped.authored.map(n=>n.fill.angle),boxMax:Object.values(dropped.measured.paths).map(p=>p.boxMax)}};
  const shot=native.lanes[lane].legacy;
  assert.equal(shot.savedSha256,bound.saved.sha256);
  skia[lane]={legacyRgb:shot.pixels,modelMax:Object.values(shot.measured).map(p=>p.modelMax),
    size:shot.size,savedSha256:shot.savedSha256,pngSha256:shot.pngSha256,liveNativeInput:false};
}
const text=JSON.stringify(header,null,2).slice(0,-2)+',\n  "browser": {\n'+compact(web)+
  '\n  },\n  "native": {\n'+compact(skia)+'\n  }\n}\n';
await writeFile(out,text);
