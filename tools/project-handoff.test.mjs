import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { planProjectHandoff } from './project-handoff.mjs';

const examples = new URL('fixtures/project-handoff/', import.meta.url);
const doc = JSON.parse(readFileSync(new URL('nova-card.op', examples), 'utf8'));
const mapping = JSON.parse(readFileSync(new URL('nova-mapping.json', examples), 'utf8'));
const project = readFileSync(new URL('../crates/op-html/tests/fixtures/nova_store.html', import.meta.url), 'utf8');
const selected = { selectedIds: ['nova-card'], activePageId: 'nova-products' };
const snapshot = { document: doc, activePageIndex: 0 };

test('maps only the selected product and reuses real NOVA token declarations', () => {
  const plan = planProjectHandoff(snapshot, selected, mapping, project);
  assert.equal(plan.props.title, 'Cloud Pods Studio');
  assert.equal(plan.props.actionLabel, 'Add Cloud Pods Studio to bag');
  assert.equal(plan.slots.actionText.layer, 'nova-plus');
  assert.deepEqual(plan.tokens['product-action'], { property: '--blue', value: '#2859f6' });
  assert.deepEqual(planProjectHandoff(snapshot, selected, mapping, project), plan);
});

test('edited design props reach the same project slot without changing tokens', () => {
  const edited = structuredClone(snapshot);
  edited.document.pages[0].children[0].children[1].content = 'Quiet focus on the commute';
  const plan = planProjectHandoff(edited, selected, mapping, project);
  assert.equal(plan.props.description, 'Quiet focus on the commute');
  assert.equal(plan.tokens['product-muted'].property, '--muted');
});

test('refuses a multi-selection, wrong page, or slot outside the chosen frame', () => {
  assert.throws(() => planProjectHandoff(snapshot, { ...selected, selectedIds: ['nova-card', 'other'] }, mapping, project), /one Frame/);
  assert.throws(() => planProjectHandoff(snapshot, { ...selected, activePageId: 'other' }, mapping, project), /different pages/);
  const wrong = structuredClone(mapping);
  wrong.slots[0].layer = 'other-card-title';
  assert.throws(() => planProjectHandoff(snapshot, selected, wrong, project), /found 0/);
});

test('reports drift instead of silently copying a color or inventing a token', () => {
  assert.throws(() => planProjectHandoff(snapshot, selected, mapping, project.replace('#2859f6', '#ff0000')), /Project token --blue/);
  const changed = structuredClone(snapshot);
  changed.document.pages[0].children[0].children[0].fill[0].color = '#17223b';
  assert.throws(() => planProjectHandoff(changed, selected, mapping, project), /must use the mapped design token/);
});

test('the review patch applies to the existing fixture and leaves its CSS intact', () => {
  const copy = mkdtempSync(join(tmpdir(), 'op-nova-handoff-'));
  try {
    const entry = join(copy, 'nova_store.html');
    writeFileSync(entry, project);
    const patch = fileURLToPath(new URL('nova-project.patch', examples));
    execFileSync('git', ['apply', patch], { cwd: copy });
    const integrated = readFileSync(entry, 'utf8');
    assert.equal(integrated.split('</style>')[0], project.split('</style>')[0]);
    assert.match(integrated, /<article class="product" data-op-card>/);
    assert.match(integrated, /class="price"[^\n]*<button[^\n]*data-op-slot="actionText"/);
    assert.match(integrated, /src="\.\/nova-card\.mjs"/);
  } finally {
    rmSync(copy, { recursive: true, force: true });
  }
});
