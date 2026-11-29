import assert from 'node:assert/strict';
import test from 'node:test';
import {browserAddress, BrowserAddressHistory} from '../src/live_browser_overlay.js';

test('authoring addresses stay strict while presentation addresses can be transient', () => {
  const editor='https://editor.example', daemon='http://127.0.0.1:8400';
  const source='https://site.example/welcome';
  const visited=source+'?tab=profile#tip';
  assert.equal(browserAddress(source,editor,daemon),source);
  assert.equal(browserAddress(visited,editor,daemon),null);
  assert.equal(browserAddress(visited,editor,daemon,true),visited);
  for(const input of [editor+'/deck',daemon+'/api', 'file:///tmp/a', 'data:text/html,a',
    'javascript:void(0)', 'https://user:password@site.example/', '/welcome',
    'https://site.example/f\too', source+'x'.repeat(2048)]) {
    assert.equal(browserAddress(input,editor,daemon,true),null,input);
  }
});

test('address history follows toolbar visits and truncates only the forward branch', () => {
  const history=new BrowserAddressHistory('a');
  assert.equal(history.step(-1),null);
  assert.equal(history.visit('a'),'a');
  assert.equal(history.visit('b'),'b');
  history.visit('c');
  assert.equal(history.step(-1),'b');
  assert.equal(history.step(1),'c');
  history.step(-1);
  history.visit('d');
  assert.equal(history.step(1),null);
  assert.equal(history.step(-1),'b');
  assert.equal(history.step(-1),'a');
});
