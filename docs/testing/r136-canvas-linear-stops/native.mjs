// Compare the actual browser-saved edits with the same Skia render path.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { mkdir, mkdtemp, readFile, realpath, rm, writeFile } from 'node:fs/promises';
import { homedir, tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { screenPng } from '../../../tools/replay-editor-pixels.mjs';
import { digest, editWitness, sha } from '../r124-gradient-inspector/browser.mjs';

const [desktopArg, legacyArg, placedArg, outputArg] = process.argv.slice(2);
assert(desktopArg && legacyArg && placedArg && outputArg, 'Usage: node native.mjs DESKTOP LEGACY_WEB_OUT PLACED_WEB_OUT NATIVE_OUT');
const desktop = await realpath(desktopArg);
const output = resolve(outputArg);
const scratch = await mkdtemp(join(tmpdir(), 'op-r136-skia-'));
const profile = join(scratch, 'profile');
const launcher = process.platform === 'darwin' && existsSync('/usr/bin/sandbox-exec') ? '/usr/bin/sandbox-exec' : desktop;
const policy = `(version 1)(allow default)(deny network*)(deny file-read* file-write* (subpath ${JSON.stringify(join(homedir(), '.openpencil'))}))`;
const result = { desktop: await digest(desktop), liveNativeInput: false, cases: [] };
try {
  await mkdir(profile);
  for (const [mode, directory] of [['legacy', legacyArg], ['placed', placedArg]]) {
    for (const lane of ['wide', 'narrow']) {
      const folder = resolve(directory, lane);
      const receipt = JSON.parse(await readFile(join(folder, 'receipt.json')));
      const reopened = JSON.parse(await readFile(join(folder, 'reopen', 'receipt.json')));
      const saved = join(folder, 'saved.op');
      assert.equal(receipt.saved.status, 200);
      assert.equal(receipt.saved.sha256, await digest(saved));
      assert.equal(reopened.reopened.sha256, receipt.saved.sha256);
      const target = join(output, mode, lane);
      await mkdir(target, { recursive: true });
      const render = ['--render-shots', saved, target, '2'];
      execFileSync(launcher, launcher === desktop ? render : ['-p', policy, desktop, ...render], {
        cwd: scratch, env: { ...process.env, OPENPENCIL_DEV_PROFILE_DIR: profile, OPENPENCIL_RENDER_MARGIN: '0' },
        stdio: ['ignore', 'ignore', 'inherit'], timeout: 45000,
      });
      const bytes = await readFile(join(target, 'n9.png'));
      const image = screenPng(bytes.toString('base64'));
      assert.deepEqual([image.width, image.height], [520, 300]);
      const actual = editWitness.map(([x,y]) => [...image.pixel(x*2,y*2)]);
      const maxChannelDelta = Math.max(...actual.flatMap((pixel,i) => pixel.map((value,j) => Math.abs(value-receipt.savedPaint[i][j]))));
      assert(maxChannelDelta <= 2, `${mode} ${lane}: ${JSON.stringify(actual)} vs ${JSON.stringify(receipt.savedPaint)}`);
      result.cases.push({ mode, lane, view: receipt.view, artifact: receipt.artifact,
        trustedInputs: receipt.input.length, hoverSample: receipt.steps['02-interior-hover'].probes[0],
        saved: receipt.saved, edits: receipt.edits, pngSha256: sha(bytes), maxChannelDelta, actual });
    }
  }
  await writeFile(join(output, 'integrated-receipts.json'), JSON.stringify(result, null, 2) + '\n');
} finally {
  await rm(scratch, { recursive: true, force: true });
}
