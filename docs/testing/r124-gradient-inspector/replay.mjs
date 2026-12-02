import assert from 'node:assert/strict';
import { realpath } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { pen } from './pen.mjs';
import { openpencil } from './openpencil.mjs';

const [output, inputBundle, inputBinary, which='both', screen='both'] = process.argv.slice(2);
assert(output&&inputBundle&&inputBinary&&['pen','openpencil','both'].includes(which)&&['wide','narrow','both'].includes(screen),
  'Usage: node replay.mjs OUT VERIFIED_PACKAGE VERIFIED_WEB_SERVER [both|pen|openpencil] [both|wide|narrow]');
const out=resolve(output), bundle=await realpath(inputBundle), binary=await realpath(inputBinary);
process.env.OPENPENCIL_REPLAY_DAEMON=binary; // Isolated harness must never fall back to a different build.
for(const [label,width] of [['wide',1100],['narrow',760]]) {
  if(screen!=='both'&&screen!==label)continue;
  const view=[width,760,2];
  if(which!=='openpencil') {
    await pen(join(out,'pen-'+label),view);
    console.log(`Pen ${label}: settled receipts and undo verified`);
  }
  if(which!=='pen') {
    await openpencil(join(out,'openpencil-'+label),view,bundle,binary);
    console.log(`OpenPencil ${label}: settled receipts and undo verified`);
  }
}
