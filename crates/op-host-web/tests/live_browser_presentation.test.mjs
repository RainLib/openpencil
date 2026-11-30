import assert from 'node:assert/strict';
import test from 'node:test';
import {browserAddress, browserViewport, BrowserAddressHistory} from '../src/live_browser_overlay.js';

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

test('a new blank sidebar does not manufacture an address or a Back entry', () => {
  const history = new BrowserAddressHistory('');
  assert.equal(history.current, '');
  assert.equal(history.canBack, false);
  assert.equal(history.visit('https://site.example/'), 'https://site.example/');
  assert.equal(history.canBack, false);
  assert.equal(history.step(-1), null);
});

test('device dimensions stay fixed while responsive zoom adjusts CSS viewport', () => {
  assert.deepEqual(browserViewport(720, 450), {width:720,height:450,scale:1,left:0,top:0});
  assert.deepEqual(browserViewport(720, 450, 1.25), {width:576,height:360,scale:1.25,left:0,top:0});
  const fixed = browserViewport(390, 844, 0.5, [390, 844]);
  assert.deepEqual(fixed, {width:390,height:844,scale:0.5,left:97.5,top:211});
  assert.equal(browserViewport(760, 680, 1, [1180,820]).scale, 760/1180);
});
