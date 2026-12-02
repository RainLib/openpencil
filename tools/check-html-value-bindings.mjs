// Browser regression against actual HTML artifacts from op codegen:export.
// Serve the baseline, fixed WEB-01, and explicit-handler outputs on loopback.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';

const urls = process.argv.slice(2);
assert.equal(urls.length, 3, 'Usage: node tools/check-html-value-bindings.mjs BEFORE_URL AFTER_URL EXPLICIT_URL');
for (const raw of urls) {
  const url = new URL(raw);
  assert.equal(url.protocol, 'http:');
  assert.equal(url.hostname, '127.0.0.1');
}

function orca(...args) {
  const out = JSON.parse(execFileSync('orca', [...args, '--json'], { encoding: 'utf8', timeout: 15000 }));
  assert.equal(out.ok, true, JSON.stringify(out.error));
  return out.result;
}

function withPage(url, test) {
  const { browserPageId } = orca('tab', 'create', '--worktree', 'current', '--url', url);
  try {
    const page = ['--page', browserPageId];
    orca('wait', ...page, '--fn', '!!document.getElementById("op-prototype")', '--timeout', '10000');
    const action = (...args) => orca(...args, ...page, '--expect-url', url);
    const ref = (role, name) => {
      const { refs } = orca('snapshot', ...page, '--interactive');
      const match = Object.entries(refs).find(([, item]) => item.role === role && (name === undefined || item.name === name));
      assert.ok(match, `${role} ${name ?? ''} not found on ${url}`);
      return match[0];
    };
    return test({
      click: name => action('click', '--element', ref('button', name)),
      fill: (role, name, value) => action('fill', '--element', ref(role, name), '--value', value),
      read: expression => JSON.parse(action('eval', '--expression', `JSON.stringify(${expression})`).result),
      wait: expression => orca('wait', ...page, '--fn', expression, '--timeout', '6000'),
    });
  } finally {
    orca('tab', 'close', '--page', browserPageId);
  }
}

const readDraft = `({
  route: document.querySelector('[data-op-stage]').dataset.opRoute,
  typed: document.querySelector('[data-op-target="test-field"] input').value,
  draft: document.querySelector('[data-op-target="draft-status"]').textContent.trim(),
  taps: document.querySelector('[data-op-target="tap-status"]').textContent
})`;
const readReceipt = `({
  route: document.querySelector('[data-op-stage]').dataset.opRoute,
  receipt: document.querySelector('[data-op-target="receipt-label"]').textContent.trim(),
  taps: document.querySelector('[data-op-target="receipt-taps"]').textContent
})`;

const hasText = (id, expected) =>
  `document.querySelector('[data-op-target="${id}"]')?.textContent.trim() === ${JSON.stringify(expected)}`;
const onRoute = path =>
  `document.querySelector('[data-op-stage]')?.dataset.opRoute === ${JSON.stringify(path)}`;

function web01(url, bound) {
  return withPage(url, page => {
    page.click('Count click');
    page.wait(hasText('tap-status', 'Clicks 1'));
    page.fill('textbox', 'WEB01-42', 'FLOW01-42');
    if (bound) page.wait(hasText('draft-status', 'Draft label: FLOW01-42'));
    const before = page.read(readDraft);
    assert.deepEqual(before, { route: '/', typed: 'FLOW01-42', draft: bound ? 'Draft label: FLOW01-42' : 'Draft label:', taps: 'Clicks 1' });
    page.click('Open receipt');
    page.wait(onRoute('/receipt'));
    const receipt = page.read(readReceipt);
    assert.deepEqual(receipt, { route: '/receipt', receipt: bound ? 'Received label: FLOW01-42' : 'Received label:', taps: 'Received clicks: 1' });
    page.click('Back to interaction desk');
    page.wait(onRoute('/'));
    const returned = page.read(readDraft);
    assert.equal(returned.route, '/');
    if (bound) assert.deepEqual(returned, before);
    return { before, receipt, returned };
  });
}

const readExplicit = `(() => {
  const field = id => document.querySelector('[data-op-target="'+id+'"]');
  return { value: field('notes-field').querySelector('textarea').value,
    changes: field('changes-status').textContent, seen: field('seen-status').textContent,
    number: field('amount-status').textContent, legacy: field('legacy-status').textContent };
})()`;

const baseline = web01(urls[0], false);
const fixed = web01(urls[1], true);
const explicit = withPage(urls[2], page => {
  const before = page.read(readExplicit);
  assert.equal(before.value, 'Seed note');
  assert.equal(before.changes, 'Notes change calls: 0');
  page.fill('textbox', 'Notes', 'Edit note A');
  page.fill('spinbutton', undefined, '42');
  page.fill('textbox', 'Explicit only', 'EXPLICIT-OK');
  page.wait(hasText('legacy-status', 'Explicit only: EXPLICIT-OK'));
  const after = page.read(readExplicit);
  assert.deepEqual(after, { value: 'Edit note A', changes: 'Notes change calls: 1',
    seen: 'Handler saw: Edit note A / Edit note A', number: 'Amount plus one: 43', legacy: 'Explicit only: EXPLICIT-OK' });
  return { before, after };
});

console.log(JSON.stringify({ baseline, fixed, explicit }, null, 2));
