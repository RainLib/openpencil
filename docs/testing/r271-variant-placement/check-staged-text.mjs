// Verify the generated fixed-name module exactly, without executing the export runtime.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFile} from 'node:fs/promises';
import {resolve} from 'node:path';
import {pathToFileURL} from 'node:url';

const pkg = resolve(process.argv[2] ?? 'target/web-package-build');
const repo = new URL('../../../', import.meta.url);
const read = path => readFile(new URL(path, repo), 'utf8');
const binding = await readFile(resolve(pkg, 'op_host_web.js'), 'utf8');
assert.match(binding, /from ['"]\.\/assets\/editor-text-assets\.js['"]/);
const {shadcnKitJson, htmlPrototypeRuntime, motionPresetSource} =
  await import(pathToFileURL(resolve(pkg, 'assets/editor-text-assets.js')));
const kit = await read('crates/op-editor-core/assets/shadcn-kit.json');
const expressions = await read('crates/op-codegen/src/html_prototype/expression.js');
const runtime = await read('crates/op-codegen/src/codegen_html_prototype.js');
assert.equal(shadcnKitJson(), kit);
assert.equal(htmlPrototypeRuntime(), expressions + runtime);
const sha = value => createHash('sha256').update(value).digest('hex');
const motion = [];
for (const [index, name] of ['candlesticks', 'spark_burst', 'iridescent_glass'].entries()) {
  const source = await read(`crates/op-pen-loader/src/shader_motion/${name}.sksl`);
  assert.equal(motionPresetSource(index), source);
  motion.push(sha(source));
}
console.log(JSON.stringify({kitSha256:sha(kit), runtimeSha256:sha(expressions+runtime),
  motionSha256:motion, exact:true}));
