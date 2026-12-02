#!/usr/bin/env node
// Validate the actual clipboard class tokens with an existing local Tailwind
// v4 package. Never install anything or open the reference output.
import assert from 'node:assert/strict';
import {readFile, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {pathToFileURL} from 'node:url';

const [,, compilerPath, clipboardPath, compiledPath] = process.argv;
assert.ok(compilerPath && clipboardPath && compiledPath, 'TAILWIND_PACKAGE CLIPBOARD_HTML COMPILED_HTML required');
const pkg = resolve(compilerPath);
const metadata = JSON.parse(await readFile(join(pkg, 'package.json'), 'utf8'));
assert.equal(metadata.name, 'tailwindcss');
assert.match(metadata.version, /^4\./);
const {compile, __unstable__loadDesignSystem} = await import(pathToFileURL(join(pkg, 'dist/lib.mjs')));
const html = await readFile(clipboardPath, 'utf8');
const style = /<style id="op-tailwind-utilities">[\s\S]*?<\/style>/;
assert.match(html, style);
assert.notEqual(resolve(clipboardPath), resolve(compiledPath));

const classes = [...new Set([...html.matchAll(/\bclass="([^"]+)"/g)].flatMap(m => m[1].split(/\s+/)))].sort();
assert.ok(classes.length > 3);
const source = (await readFile(join(pkg, 'theme.css'), 'utf8')) + '\n@tailwind utilities;';
const design = await __unstable__loadDesignSystem(source);
const rules = design.candidatesToCss(classes);
assert.deepEqual(classes.filter((_, i) => !rules[i]), [], 'every clipboard class must be a real utility');
const generator = await compile(source);
const css = generator.build(classes);
await writeFile(compiledPath, html.replace(style, () => '<style id="op-tailwind-utilities">\n' + css + '\n</style>'));
console.log(JSON.stringify({version:metadata.version, classes, cssBytes:Buffer.byteLength(css)}));
