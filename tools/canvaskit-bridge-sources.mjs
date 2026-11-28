// Read the module graph served through the wasm-bindgen entry. Probes may
// instrument an individual module or overlay the source graph on an old bundle.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { dirname, join, posix } from 'node:path';

export async function readBridgeGraph(entryPath, relative = 'op_ck_bridge.js') {
  const files = new Map();
  async function visit(path, route) {
    if (files.has(route)) return files.get(route);
    const source = await readFile(path, 'utf8');
    const file = { path, route, source, original: source };
    files.set(route, file);
    for (const [, specifier] of source.matchAll(/\b(?:from|import)\s+['"](\.[^'"\n]+)['"]/g)) {
      assert.match(specifier, /^\.\/op_ck_bridge_[a-z_]+\.js$/, 'bridge imports are declared sibling snippets');
      await visit(join(dirname(path), specifier), posix.join(posix.dirname(route), specifier));
    }
    return file;
  }
  const entry = await visit(entryPath, relative);
  return { entry, files: [...files.values()] };
}

export async function readPackageBridge(bundle) {
  const generated = await readFile(join(bundle, 'op_host_web.js'), 'utf8');
  const paths = new Set(Array.from(
    generated.matchAll(/from ['"]\.\/(snippets\/[^/'"\n]+\/src\/op_ck_bridge\.js)['"]/g), match => match[1],
  ));
  assert.equal(paths.size, 1, 'one CanvasKit entry in the generated module');
  const [entry] = paths;
  return readBridgeGraph(join(bundle, entry), entry);
}

export function bridgeSeamOwner(graph, seam) {
  const matches = graph.files.filter(file => file.source.includes(seam));
  assert.equal(matches.length, 1, `bridge module owning ${seam}`);
  assert.equal(matches[0].source.split(seam).length, 2, `unique bridge seam ${seam}`);
  return matches[0];
}

export function tapBridge(graph, seam, replace) {
  const file = bridgeSeamOwner(graph, seam);
  file.source = file.source.replace(seam, () => replace(seam));
}

export function bridgeResponses(graph, base, { overlay = false } = {}) {
  return new Map(graph.files.filter(file => overlay || file.source !== file.original)
    .map(file => [new URL('/pkg/' + file.route, base).href, file.source]));
}

// New text modules resolve the target at each draw. Old single-file bundles
// still close over the same mutable `canvas`, so either can supply a receipt.
export const traceCanvas = "(typeof getCanvas === 'function' ? getCanvas() : canvas)";

export function registeredDrawSeam(source) {
  const moved = '          getCanvas().drawText(seg.text, cx, y, p, f);';
  return source.includes(moved) ? moved : '          canvas.drawText(seg.text, cx, y, p, f);';
}
