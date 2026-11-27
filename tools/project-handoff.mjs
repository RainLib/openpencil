#!/usr/bin/env node
// Small, local handoff adapter. The consumer owns the components and CSS.
// This tool maps a selected frame's explicit slots to props, never writes files.
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

const HEX = /^#[0-9a-f]{6}$/i;

function requireThat(condition, message) {
  if (!condition) throw new Error(message);
}

function* walk(nodes) {
  for (const node of nodes ?? []) {
    yield node;
    yield* walk(node.children);
  }
}

function findUnique(nodes, id) {
  const matches = [...walk(nodes)].filter(node => node.id === id);
  requireThat(matches.length === 1, `Expected one layer ${id}, found ${matches.length}`);
  return matches[0];
}

function readProjectColors(source) {
  const inlineSheets = [...source.matchAll(/<style\b[^>]*>([\s\S]*?)<\/style\s*>/gi)];
  const css = (inlineSheets.length ? inlineSheets.map(match => match[1]).join('\n') : source)
    .replace(/\/\*[\s\S]*?\*\//g, '');
  const tokens = new Map();
  for (const [, token, value] of css.matchAll(/(?:^|[;{])\s*(--[\w-]+)\s*:\s*([^;}]+)(?=[;}])/gm)) {
    if (!tokens.has(token)) tokens.set(token, new Set());
    tokens.get(token).add(value.trim().toLowerCase());
  }
  return tokens;
}

/** Resolve one live selection against an explicit, project-owned contract. */
export function planProjectHandoff(snapshot, selection, manifest, projectStyles) {
  const { document, activePageIndex = 0 } = snapshot;
  requireThat(document && typeof document === 'object', 'Expected an editor document snapshot');
  const selected = selection.selectedIds;
  requireThat(Array.isArray(selected) && selected.length === 1, 'Select exactly one Frame in OpenPencil');
  const frameId = selected[0];
  requireThat(frameId === manifest.frameId, `Select the configured Frame ${manifest.frameId}`);
  const page = document.pages?.[activePageIndex];
  const pageId = page?.id ?? String(activePageIndex);
  requireThat(pageId === selection.activePageId, 'Selection and document snapshot are from different pages');
  const frame = findUnique(page?.children ?? document.children, frameId);
  requireThat(frame.type === 'frame', `Layer ${frameId} is not a Frame`);

  const declared = readProjectColors(projectStyles);
  const tokens = Object.create(null);
  for (const [name, target] of Object.entries(manifest.tokens ?? {})) {
    const design = document.variables?.[name];
    requireThat(design?.type === 'color' && typeof design.value === 'string' && HEX.test(design.value),
      `Expected a scalar hex color for design token ${name}`);
    const values = declared.get(target);
    requireThat(values?.size === 1 && values.has(design.value.toLowerCase()),
      `Project token ${target} is missing, ambiguous, or differs from ${name} (${design.value})`);
    tokens[name] = { property: target, value: design.value.toLowerCase() };
  }

  requireThat(Array.isArray(manifest.slots) && manifest.slots.length > 0, 'Declare the component slots to map');
  const props = Object.create(null);
  const slots = Object.create(null);
  for (const { prop, layer, read, token } of manifest.slots) {
    requireThat(typeof prop === 'string' && prop && !Object.hasOwn(props, prop), `Invalid or duplicate prop ${prop}`);
    const node = findUnique(frame.children, layer);
    requireThat(read === 'text' || read === 'buttonLabel', `Unsupported slot field ${read}`);
    const value = read === 'text' && node.type === 'text' ? node.content
      : read === 'buttonLabel' && node.semantics?.role === 'button' ? node.semantics.label : null;
    requireThat(typeof value === 'string' && value.trim(), `Missing ${read} on layer ${layer}`);
    if (token !== undefined) {
      requireThat(Object.hasOwn(tokens, token) && Array.isArray(node.fill) &&
        node.fill.some(paint => paint.type === 'solid' && paint.color === `$${token}`),
      `Layer ${layer} must use the mapped design token ${token}`);
    }
    props[prop] = value;
    slots[prop] = { layer, read, ...(token === undefined ? {} : { token }) };
  }

  return { frameId, pageId, component: manifest.component, props, slots, tokens };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    const args = process.argv.slice(2);
    requireThat(args.length === 4, 'Usage: node tools/project-handoff.mjs snapshot.json selection.json mapping.json project.css-or-html');
    const [snapshot, selection, mapping] = args.slice(0, 3).map(path => JSON.parse(readFileSync(path, 'utf8')));
    const output = planProjectHandoff(snapshot, selection, mapping, readFileSync(args[3], 'utf8'));
    process.stdout.write(`${JSON.stringify(output, null, 2)}\n`);
  } catch (error) {
    console.error(`OpenPencil handoff: ${error.message}`);
    process.exitCode = 1;
  }
}
