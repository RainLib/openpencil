const $ = id => document.getElementById(id);
const api = '/api/review';
const home = location.pathname === '/review';
const snapshot = home ? '' : encodeURIComponent(location.pathname.split('/').at(-1));
const reviewPath = api + '/' + snapshot;
const viewport = $('viewport');
const image = $('preview');
const dialog = $('owner-tools');
const toolButtons = [...document.querySelectorAll('button[data-tool]')];
const panels = {
  variables: ['variables-button', 'variables-panel', 'variables-panel'],
  find: ['find-button', 'find-panel', 'layer-query'],
  more: ['more-button', 'more-panel', 'fit-menu'],
  options: ['comment-options-button', 'comment-options', 'hide-comments'],
};
const state = {
  review: null, busy: false, extendedComments: false, layers: [], layer: null,
  context: window.innerWidth >= 700, comments: window.innerWidth >= 560, popover: null,
  tool: 'move', handHeld: false, drag: null, tab: 'open', threadId: null,
  showPins: true, pins: [], draft: null,
};
const camera = {x: 0, y: 0, scale: 1, width: 0, height: 0, fitted: true};
const minZoom = .01;
const maxZoom = 8;
let noticeTimer;

function node(tag, text, className) {
  const element = document.createElement(tag);
  if (text !== undefined) element.textContent = text;
  if (className) element.className = className;
  return element;
}

function notice(text, error = false) {
  clearTimeout(noticeTimer);
  const bar = $('status');
  const inDialog = $('manage-status');
  const target = dialog.open ? inDialog : bar;
  target.textContent = text;
  target.hidden = !text;
  (dialog.open ? bar : inDialog).hidden = true;
  bar.classList.toggle('error', error);
  if (text && !error && !home) noticeTimer = setTimeout(() => { target.hidden = true; }, 3200);
}

function closeReview() {
  if (dialog.open) dialog.close();
  state.review = null;
  $('review').hidden = true;
  image.hidden = true;
  image.removeAttribute('src');
  $('download').hidden = true;
  $('download').removeAttribute('href');
}

async function request(path, data) {
  const response = await fetch(path, data === undefined ? {cache: 'no-store'} : {
    method: 'POST', headers: {'Content-Type': 'application/json'}, body: JSON.stringify(data),
  });
  const payload = await response.json().catch(() => null);
  if (!response.ok) {
    const missingReview = response.status === 404 && payload?.error !== 'review-thread-not-found'
      && (path === reviewPath || payload?.error === 'review-not-found');
    if (!home && (response.status === 401 || missingReview)) closeReview();
    throw new Error(payload?.message || 'Request failed (HTTP ' + response.status + ')');
  }
  return payload;
}

function readPolicy(form) {
  return {
    allowComments: form.elements.comments.checked,
    allowDownload: form.elements.download.checked,
  };
}

function action(run) {
  return async event => {
    event.preventDefault();
    if (state.busy) return;
    const button = event.submitter || event.currentTarget;
    state.busy = true;
    button.disabled = true;
    notice('');
    try { await run(); }
    catch (error) { notice(error.message, true); }
    finally {
      state.busy = false;
      button.disabled = false;
      if (!home && state.review) updateCursor();
    }
  };
}

function onClick(id, run) { $(id).addEventListener('click', run); }
function onSubmit(id, run) {
  const form = $(id);
  form.addEventListener('submit', action(() => run(form)));
}
function badge(value) { return 'Version ' + value.version; }
function initials(name) { return Array.from(String(name || '?').trim())[0]?.toUpperCase() || '?'; }
function clamp(value, lo, hi) { return Math.max(lo, Math.min(value, hi)); }

// Canvas geometry is measured in CSS pixels. Captured anchors and bounds
// remain normalized to the raster, independent of zoom, DPR and panel layout.
function canvasFrame() {
  const full = viewport.getBoundingClientRect();
  const rail = $('tool-rail').getBoundingClientRect();
  const dock = $('comments-dock').getBoundingClientRect();
  const x = rail.right - full.left + 8;
  const right = state.comments ? dock.left - full.left - 8 : full.width - 8;
  return {x, y: 56, width: (right > x + 90 ? right : full.width - 8) - x, height: full.height - 104};
}

function frameCenter(frame = canvasFrame()) {
  return {x: frame.x + frame.width / 2, y: frame.y + frame.height / 2};
}

function toViewport(point) {
  return {x: camera.x + point.x * camera.width * camera.scale, y: camera.y + point.y * camera.height * camera.scale};
}

function imagePoint(event) {
  const rect = viewport.getBoundingClientRect();
  return anchorOf({
    x: (event.clientX - rect.left - camera.x) / (camera.width * camera.scale),
    y: (event.clientY - rect.top - camera.y) / (camera.height * camera.scale),
  });
}

function drawPin(element, anchor, width, height) {
  element.hidden = !anchor || !camera.width;
  if (element.hidden) return;
  const point = toViewport(anchor);
  element.style.left = point.x + 'px';
  element.style.top = point.y + 'px';
  element.hidden = point.x < 0 || point.x > width || point.y < 0 || point.y > height;
}

function drawCamera() {
  const width = viewport.clientWidth, height = viewport.clientHeight;
  $('raster').style.transform = 'translate(' + camera.x + 'px, ' + camera.y + 'px) scale(' + camera.scale + ')';
  $('zoom-value').textContent = camera.width ? Math.round(100 * camera.scale) + '%' : '—';
  const highlight = $('layer-highlight');
  highlight.hidden = !state.layer || !camera.width;
  if (!highlight.hidden) {
    const bounds = state.layer.bounds;
    const point = toViewport(bounds);
    highlight.style.left = point.x + 'px';
    highlight.style.top = point.y + 'px';
    highlight.style.width = bounds.width * camera.width * camera.scale + 'px';
    highlight.style.height = bounds.height * camera.height * camera.scale + 'px';
  }
  for (const pin of state.pins) drawPin(pin.element, pin.anchor, width, height);
  drawPin($('draft-pin'), state.draft?.anchor, width, height);
}

function moveCamera(x, y, scale, fitted = false) {
  Object.assign(camera, {x, y, scale, fitted});
  drawCamera();
}

function centerCanvas(point, scale, fitted = false) {
  if (!camera.width) return;
  const center = frameCenter();
  moveCamera(center.x - point.x * camera.width * scale, center.y - point.y * camera.height * scale, scale, fitted);
}

function fitCanvas() {
  if (!camera.width) return;
  const box = canvasFrame();
  const scale = clamp(Math.min((box.width - 24) / camera.width, (box.height - 24) / camera.height), minZoom, 1);
  centerCanvas({x: .5, y: .5}, scale, true);
}

function zoomAt(point, factor) {
  if (!camera.width) return;
  const scale = clamp(camera.scale * factor, minZoom, maxZoom);
  const ratio = scale / camera.scale;
  if (ratio !== 1) {
    moveCamera(point.x + (camera.x - point.x) * ratio, point.y + (camera.y - point.y) * ratio, scale);
  }
}

function pan(dx, dy) {
  if (camera.width) moveCamera(camera.x + dx, camera.y + dy, camera.scale);
}

function loadPreview() {
  const path = reviewPath + '/preview/' + state.review.version;
  if (image.getAttribute('src') === path && (!image.complete || image.naturalWidth)) return;
  camera.width = camera.height = 0;
  camera.fitted = true;
  image.hidden = true;
  const loading = $('preview-state');
  loading.textContent = 'Loading canvas…';
  loading.hidden = false;
  image.removeAttribute('src');
  image.src = path;
  drawCamera();
}

function anchorOf(anchor) {
  return anchor && [anchor.x, anchor.y].every(v => Number.isFinite(v) && v >= 0 && v <= 1) ? anchor : null;
}

function visibleLayers(layers) {
  if (!Array.isArray(layers)) return [];
  return layers.flatMap(layer => {
    const {x, y, width, height} = layer.bounds || {};
    if (![x, y, width, height].every(Number.isFinite) || typeof layer.name !== 'string' || !layer.name.trim()) return [];
    const left = Math.max(0, x), top = Math.max(0, y);
    const right = Math.min(1, x + width), bottom = Math.min(1, y + height);
    if (right <= left || bottom <= top) return [];
    return [{id: layer.id, name: layer.name, bounds: {x: left, y: top, width: right - left, height: bottom - top}}];
  });
}

function selectLayer(layer, navigate = false) {
  state.layer = layer;
  $('context-selection').hidden = !layer;
  $('selected-layer').textContent = layer?.name || '';
  if (navigate && layer && camera.width) {
    const {x, y, width, height} = layer.bounds;
    const box = canvasFrame();
    const target = Math.min(box.width * .72 / (width * camera.width), box.height * .72 / (height * camera.height));
    centerCanvas({x: x + width / 2, y: y + height / 2}, clamp(Math.min(Math.max(camera.scale, 1.5), target), minZoom, maxZoom));
  } else drawCamera();
}

function layerAt(point) {
  if (!point) return null;
  let area = Infinity, match = null;
  for (const layer of state.layers) {
    const {x, y, width, height} = layer.bounds;
    if (point.x >= x && point.x <= x + width && point.y >= y && point.y <= y + height && width * height <= area) {
      area = width * height;
      match = layer;
    }
  }
  return match;
}

function useLayer(layer) {
  setPopover(null);
  selectTool('move');
  selectLayer(layer, true);
  viewport.focus({preventScroll: true});
}

function renderFind() {
  const query = $('layer-query').value.trim().toLowerCase();
  const matches = state.layers.filter(layer => layer.name.toLowerCase().includes(query));
  const results = $('layer-results');
  results.replaceChildren(...matches.map(layer => {
    const item = node('li');
    const button = node('button', layer.name);
    button.type = 'button';
    button.addEventListener('click', () => useLayer(layer));
    item.append(button);
    return item;
  }));
  const empty = $('find-empty');
  empty.textContent = state.layers.length ? 'No matching layers.' : 'No visible layers were captured.';
  empty.hidden = matches.length > 0;
}

function renderVariables(variables) {
  const values = Array.isArray(variables) ? variables : [];
  const rows = values.flatMap(variable => {
    if (typeof variable.name !== 'string' || !['string', 'number', 'boolean'].includes(typeof variable.value)) return [];
    const row = node('div');
    row.append(node('dt', variable.name), node('dd', String(variable.value)));
    return [row];
  });
  $('variables-list').replaceChildren(...rows);
  $('no-variables').hidden = rows.length > 0;
}

function setPopover(next, focus = false) {
  const previous = state.popover;
  state.popover = next;
  for (const [name, [button, panel]] of Object.entries(panels)) {
    $(panel).hidden = next !== name;
    $(button).setAttribute('aria-expanded', String(next === name));
  }
  if (focus) {
    const target = next ? panels[next][2] : previous && panels[previous][0];
    if (target) $(target).focus({preventScroll: true});
  }
}

function syncPanels() {
  $('context').hidden = !state.context;
  $('comments-dock').hidden = !state.comments;
  $('review').classList.toggle('context-closed', !state.context);
  $('review').classList.toggle('comments-closed', !state.comments);
  $('toggle-context').setAttribute('aria-expanded', String(state.context));
  $('toggle-comments').setAttribute('aria-expanded', String(state.comments));
  $('context-menu').textContent = (state.context ? 'Hide' : 'Show') + ' snapshot details';
  $('comments-menu').textContent = (state.comments ? 'Hide' : 'Show') + ' Comments';
  if (!state.comments && state.popover === 'options') setPopover(null);
  if (camera.fitted) fitCanvas();
}

function setPanel(panel, open) {
  state[panel] = open;
  if (open && window.innerWidth <= 640) state[panel === 'context' ? 'comments' : 'context'] = false;
  syncPanels();
}

function updateCursor() {
  viewport.dataset.tool = state.handHeld ? 'hand' : state.tool;
  viewport.dataset.canAnchor = String(Boolean(state.extendedComments && state.review?.canComment));
}

function selectTool(tool) {
  state.tool = tool;
  for (const button of toolButtons) button.setAttribute('aria-pressed', String(button.dataset.tool === tool));
  setPopover(null);
  if (tool === 'comment') setPanel('comments', true);
  updateCursor();
}

function comments() { return Array.isArray(state.review?.comments) ? state.review.comments : []; }
function currentThread() { return comments().find(comment => comment.id === state.threadId); }
function currentAnchor(comment) { return comment.version === state.review.version ? anchorOf(comment.anchor) : null; }
function commentsInTab() { return comments().filter(comment => Boolean(comment.resolved) === (state.tab === 'resolved')); }

function describeAnchor(comment) {
  if (!anchorOf(comment.anchor)) return 'General feedback';
  return currentAnchor(comment) ? 'On this canvas' : 'Pinned on version ' + comment.version + ' · No marker on this canvas';
}

function setThread(id) {
  if (state.threadId !== id) $('reply-form').reset();
  state.threadId = id;
}

function openThread(id) {
  const comment = comments().find(item => item.id === id);
  if (!comment) return;
  setThread(id);
  state.tab = comment.resolved ? 'resolved' : 'open';
  setPanel('comments', true);
  renderComments();
  const anchor = currentAnchor(comment);
  if (anchor) centerCanvas(anchor, camera.scale);
  $('thread-back').focus({preventScroll: true});
}

function closeThread() {
  const id = state.threadId;
  setThread(null);
  renderComments();
  const previous = [...$('comments').querySelectorAll('button')].find(button => button.dataset.commentId === String(id));
  (previous || $('comments-' + state.tab)).focus({preventScroll: true});
}

function renderPins() {
  const container = $('pins');
  const label = (state.showPins ? 'Hide' : 'Show') + ' markers on canvas';
  $('toggle-markers').setAttribute('aria-label', label);
  $('toggle-markers').title = label;
  $('markers-icon').setAttribute('href', state.showPins ? '#i-eye' : '#i-eye-off');
  state.pins = !state.showPins ? [] : commentsInTab().flatMap(comment => {
    const anchor = currentAnchor(comment);
    if (!anchor) return [];
    const element = node('button', initials(comment.author), 'pin');
    element.type = 'button';
    element.dataset.commentId = comment.id;
    element.title = comment.author + ' · ' + badge(comment);
    element.setAttribute('aria-label', 'Comment from ' + element.title);
    if (state.threadId === comment.id) element.setAttribute('aria-current', 'true');
    element.addEventListener('click', () => openThread(comment.id));
    return [{element, anchor}];
  });
  container.replaceChildren(...state.pins.map(pin => pin.element));
  drawCamera();
}

function renderThread(thread) {
  $('thread-root').replaceChildren(
    node('strong', thread.author + ' · ' + badge(thread), 'comment-author'),
    node('p', describeAnchor(thread), 'comment-meta'),
    node('p', thread.text, 'thread-text'),
  );
  const replies = Array.isArray(thread.replies) ? thread.replies : [];
  $('replies').replaceChildren(...replies.map(reply => {
    const item = node('li');
    item.append(node('strong', reply.author, 'comment-author'), node('p', reply.text, 'thread-text'));
    return item;
  }));
  const resolve = $('resolve');
  resolve.hidden = !state.review.owner || typeof thread.resolved !== 'boolean';
  resolve.textContent = thread.resolved ? 'Reopen' : 'Resolve';
}

function renderComposer(thread = currentThread()) {
  const canComment = state.review.canComment;
  $('general-comment').hidden = !canComment || Boolean(state.draft) || Boolean(thread);
  $('comments-denied').hidden = canComment;
  $('comment-form').hidden = !canComment || !state.draft;
  $('draft-label').textContent = state.draft?.anchor ? 'New pinned comment' : 'General feedback';
  $('reply-form').hidden = !canComment || Boolean(state.draft) || !Array.isArray(thread?.replies);
}

function renderComments() {
  const open = state.tab === 'open';
  for (const name of ['open', 'resolved']) {
    const tab = $('comments-' + name);
    tab.setAttribute('aria-selected', String(state.tab === name));
    tab.tabIndex = state.tab === name ? 0 : -1;
  }
  $('comment-content').setAttribute('aria-labelledby', 'comments-' + state.tab);
  const visible = commentsInTab();
  const thread = visible.find(comment => comment.id === state.threadId);
  if (!thread) setThread(null);
  $('thread').hidden = !thread;
  $('comments').hidden = Boolean(thread);
  $('comments-empty').hidden = Boolean(thread) || visible.length > 0;
  $('comments-empty-title').textContent = open ? 'No comments yet' : 'No resolved comments';
  $('comments-empty-tip').textContent = !open ? 'Resolved threads appear here.' : !state.review.canComment
    ? 'Comments will appear here.' : state.extendedComments ? 'Use Comment (C), then click the design.' : 'Add general feedback below.';
  if (thread) renderThread(thread);
  else {
    $('comments').replaceChildren(...visible.map(comment => {
      const item = node('li');
      const button = node('button', undefined, 'comment-row');
      button.type = 'button';
      button.dataset.commentId = comment.id;
      button.append(
        node('strong', comment.author + ' · ' + badge(comment), 'comment-author'),
        node('span', comment.text, 'thread-text'),
        node('span', describeAnchor(comment), 'comment-meta'),
      );
      button.addEventListener('click', () => openThread(comment.id));
      item.append(button);
      return item;
    }));
  }
  $('comment-content').scrollTop = 0;
  renderComposer(thread);
  renderPins();
}

function stageDraft(anchor) {
  if (state.busy || !state.review.canComment || (anchor && !state.extendedComments)) return;
  state.draft = {anchor, version: state.review.version};
  setPanel('comments', true);
  setThread(null);
  state.tab = 'open';
  renderComments();
  $('comment').focus({preventScroll: true});
}

function clearDraft() {
  state.draft = null;
  $('comment-form').reset();
}

function cancelDraft() {
  if (!state.draft || $('comment-form').querySelector('[type=submit]').disabled) return false;
  clearDraft();
  renderComposer();
  drawCamera();
  viewport.focus({preventScroll: true});
  return true;
}

function chooseTab(name, focus = false) {
  state.tab = name;
  setThread(null);
  renderComments();
  if (focus) $('comments-' + name).focus({preventScroll: true});
}

function render(review) {
  const changed = state.review?.version !== review.version;
  state.review = review;
  state.extendedComments = Array.isArray(review.layers) || Array.isArray(review.variables)
    || comments().some(comment => 'resolved' in comment || 'anchor' in comment || 'replies' in comment);
  state.layers = visibleLayers(review.layers);
  if (changed) selectLayer(null);
  if (changed || !review.canComment) clearDraft();
  $('review-title').textContent = review.title;
  $('review-title').title = review.title;
  document.title = review.title + ' · OpenPencil review';
  $('version').textContent = badge(review);
  $('role').textContent = review.owner ? 'Owner · Read only' : 'Read-only viewer';
  $('revision').textContent = review.sourceVersion;
  $('page-label').textContent = review.page;
  const download = $('download');
  download.hidden = !review.canDownload;
  $('download-denied').hidden = review.canDownload;
  if (review.canDownload) download.href = reviewPath + '/download/' + review.version;
  else download.removeAttribute('href');
  $('manage').hidden = dialog.hidden = !review.owner;
  if (review.owner) {
    $('review-membership').textContent = 'Invited account: ' + review.viewerId;
    const form = $('update-form');
    form.elements.comments.checked = review.policy.allowComments;
    form.elements.download.checked = review.policy.allowDownload;
  }
  $('review').hidden = false;
  loadPreview();
  syncPanels();
  updateCursor();
  renderVariables(review.variables);
  renderFind();
  renderComments();
}

async function refresh() {
  const value = await request(reviewPath);
  const changed = value.version !== state.review.version;
  render(value);
  notice(changed ? badge(value) + ' is now ready.' : 'Snapshot refreshed.');
}

function attachCamera() {
  image.addEventListener('load', () => {
    if (!state.review || !image.naturalWidth) return;
    camera.width = image.naturalWidth;
    camera.height = image.naturalHeight;
    $('raster').style.width = camera.width + 'px';
    $('raster').style.height = camera.height + 'px';
    $('preview-state').hidden = true;
    image.hidden = false;
    fitCanvas();
  });
  image.addEventListener('error', () => {
    if (state.review) $('preview-state').textContent = 'Preview unavailable. Refresh to retry.';
  });
  viewport.addEventListener('wheel', event => {
    event.preventDefault();
    if (!camera.width) return;
    const unit = event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? viewport.clientHeight : 1;
    if (!event.ctrlKey && (event.shiftKey || Math.abs(event.deltaX) > Math.abs(event.deltaY))) {
      pan(-(event.deltaX || event.deltaY) * unit, 0);
      return;
    }
    const rect = viewport.getBoundingClientRect();
    zoomAt({x: event.clientX - rect.left, y: event.clientY - rect.top}, Math.exp(-event.deltaY * unit * .0018));
  }, {passive: false});
  viewport.addEventListener('pointerdown', event => {
    if (!camera.width || state.drag || ![0, 1].includes(event.button) || event.target.closest('.pin')) return;
    const hand = state.handHeld || event.button === 1 || state.tool === 'hand';
    state.drag = {
      id: event.pointerId, x: event.clientX, y: event.clientY, origin: {x: camera.x, y: camera.y},
      canPan: hand || state.tool === 'move' || event.pointerType === 'touch', moved: false,
      tool: hand ? 'hand' : state.tool,
    };
    event.preventDefault();
    viewport.focus({preventScroll: true});
    viewport.setPointerCapture(event.pointerId);
  });
  viewport.addEventListener('pointermove', event => {
    const drag = state.drag;
    if (!drag || event.pointerId !== drag.id) return;
    const dx = event.clientX - drag.x, dy = event.clientY - drag.y;
    if (!drag.moved && Math.hypot(dx, dy) < 4) return;
    drag.moved = true;
    if (drag.canPan) {
      viewport.classList.add('dragging');
      moveCamera(drag.origin.x + dx, drag.origin.y + dy, camera.scale);
    }
  });
  function release(event, click = false) {
    const drag = state.drag;
    if (!drag || event.pointerId !== drag.id) return;
    state.drag = null;
    viewport.classList.remove('dragging');
    if (!click || drag.moved || !state.review || Math.hypot(event.clientX - drag.x, event.clientY - drag.y) >= 4) return;
    const point = imagePoint(event);
    if (drag.tool === 'comment' && point) stageDraft(point);
    if (drag.tool === 'move') selectLayer(layerAt(point));
  }
  viewport.addEventListener('pointerup', event => release(event, true));
  viewport.addEventListener('pointercancel', release);
  viewport.addEventListener('lostpointercapture', release);
  viewport.addEventListener('auxclick', event => { if (event.button === 1) event.preventDefault(); });
  window.addEventListener('blur', () => {
    state.drag = null;
    viewport.classList.remove('dragging');
  });
  window.addEventListener('resize', syncPanels);
}

function attachKeys() {
  document.addEventListener('keydown', event => {
    if (!state.review || dialog.open) return;
    const key = event.key.toLowerCase();
    if (key === 'escape') {
      if (!cancelDraft()) {
        if (state.popover) setPopover(null, true);
        else if (state.threadId !== null && state.comments) closeThread();
        else selectLayer(null);
      }
      event.preventDefault();
      return;
    }
    if (key === 'f' && (event.metaKey || event.ctrlKey) && !event.altKey) {
      event.preventDefault();
      setPopover('find', true);
      return;
    }
    if (event.metaKey || event.ctrlKey || event.altKey || event.target.closest?.('input, textarea, select, [contenteditable]')) return;
    if (key === ' ' && !event.target.closest?.('button, a')) {
      state.handHeld = true;
      updateCursor();
    } else if (key === 'v' && event.shiftKey) setPopover('variables', true);
    else if (key === 'v') selectTool('move');
    else if (key === 'h') selectTool('hand');
    else if (key === 'c') selectTool('comment');
    else if (key === 'f') setPopover('find', true);
    else if (key === '0') fitCanvas();
    else if (key === '1') centerCanvas({x: .5, y: .5}, 1);
    else if (key === '+' || key === '=') zoomAt(frameCenter(), 1.25);
    else if (key === '-') zoomAt(frameCenter(), .8);
    else if (event.target === viewport && key === 'arrowleft') pan(36, 0);
    else if (event.target === viewport && key === 'arrowright') pan(-36, 0);
    else if (event.target === viewport && key === 'arrowup') pan(0, 36);
    else if (event.target === viewport && key === 'arrowdown') pan(0, -36);
    else return;
    event.preventDefault();
  });
  function releaseHand() {
    if (state.handHeld) {
      state.handHeld = false;
      updateCursor();
    }
  }
  document.addEventListener('keyup', event => { if (event.key === ' ') releaseHand(); });
  window.addEventListener('blur', releaseHand);
}

function attachControls() {
  toolButtons.forEach(button => button.addEventListener('click', () => selectTool(button.dataset.tool)));
  for (const [name, [button]] of Object.entries(panels)) {
    onClick(button, () => setPopover(state.popover === name ? null : name, true));
  }
  document.addEventListener('pointerdown', event => {
    if (!state.popover) return;
    const [button, panel] = panels[state.popover];
    if (!$(button).contains(event.target) && !$(panel).contains(event.target)) setPopover(null);
  });
  $('layer-query').addEventListener('input', renderFind);
  $('layer-query').addEventListener('keydown', event => {
    if (event.key !== 'Enter') return;
    event.preventDefault();
    $('layer-results').querySelector('button')?.click();
  });
  onClick('clear-layer', () => { selectLayer(null); viewport.focus({preventScroll: true}); });
  onClick('toggle-context', () => setPanel('context', !state.context));
  onClick('toggle-comments', () => setPanel('comments', !state.comments));
  onClick('zoom-value', fitCanvas);
  onClick('zoom-out', () => zoomAt(frameCenter(), .8));
  onClick('zoom-in', () => zoomAt(frameCenter(), 1.25));
  for (const [id, run] of [
    ['fit-menu', fitCanvas],
    ['actual-size', () => centerCanvas({x: .5, y: .5}, 1)],
    ['context-menu', () => setPanel('context', !state.context)],
    ['comments-menu', () => setPanel('comments', !state.comments)],
  ]) onClick(id, () => { setPopover(null, true); run(); });
  onClick('refresh', action(refresh));
  onClick('more-refresh', action(async () => { setPopover(null, true); await refresh(); }));
  onClick('hide-comments', () => { setPanel('comments', false); $('toggle-comments').focus(); });
  onClick('toggle-markers', () => { state.showPins = !state.showPins; renderPins(); });
  onClick('comments-open', () => chooseTab('open'));
  onClick('comments-resolved', () => chooseTab('resolved'));
  $('comment-tabs').addEventListener('keydown', event => {
    const keys = ['ArrowLeft', 'ArrowRight', 'Home', 'End'];
    if (!keys.includes(event.key)) return;
    event.preventDefault();
    chooseTab(event.key === 'Home' || (event.key !== 'End' && state.tab === 'resolved') ? 'open' : 'resolved', true);
  });
  onClick('thread-back', closeThread);
  onClick('general-comment', () => stageDraft(null));
  onClick('cancel-comment', cancelDraft);
}

function commentText(form) {
  const text = form.elements.text.value.trim();
  if (!text) throw new Error('Write a message before posting.');
  return text;
}

function attachMutations() {
  onSubmit('comment-form', async form => {
    const draft = state.draft;
    if (!state.review.canComment || !draft) return;
    const data = {version: draft.version, text: commentText(form)};
    if (draft.anchor) data.anchor = draft.anchor;
    const value = await request(reviewPath + '/comment', data);
    clearDraft();
    setThread(null);
    state.tab = 'open';
    render(value);
    viewport.focus({preventScroll: true});
    notice('Feedback posted.');
  });
  onSubmit('reply-form', async form => {
    const thread = currentThread();
    if (!state.review.canComment || !Array.isArray(thread?.replies)) return;
    const value = await request(reviewPath + '/reply', {
      version: state.review.version, commentId: thread.id, text: commentText(form),
    });
    form.reset();
    render(value);
    if (!$('reply-form').hidden) {
      const content = $('comment-content');
      content.scrollTop = content.scrollHeight;
      $('reply').focus({preventScroll: true});
    }
    notice('Reply sent.');
  });
  onClick('resolve', action(async () => {
    const thread = currentThread();
    if (!state.review.owner || typeof thread?.resolved !== 'boolean') return;
    const resolved = !thread.resolved;
    const value = await request(reviewPath + '/resolve', {version: state.review.version, commentId: thread.id, resolved});
    setThread(null);
    render(value);
    $('comments-' + state.tab).focus({preventScroll: true});
    notice(resolved ? 'Thread resolved.' : 'Thread reopened.');
  }));
  onClick('manage', () => {
    if (!state.review.owner) return;
    setPopover(null);
    dialog.showModal();
    notice('');
  });
  onClick('close-manage', () => dialog.close());
  onSubmit('update-form', async form => {
    if (!state.review.owner) return;
    render(await request(reviewPath + '/update', {version: state.review.version, policy: readPolicy(form)}));
    dialog.close();
    notice('Published ' + badge(state.review).toLowerCase() + '. The link is unchanged.');
  });
  onClick('revoke', action(async () => {
    if (!state.review.owner) return;
    await request(reviewPath + '/revoke', {version: state.review.version});
    closeReview();
    notice('Review link revoked. Future views and downloads are blocked.');
  }));
}

async function start() {
  document.body.classList.toggle('snapshot-document', !home);
  const auth = await request('/api/auth/status');
  const name = auth.display_name;
  const identity = 'Signed in as ' + name;
  if (home) {
    $('identity').textContent = identity;
    $('publish-home').hidden = false;
    onSubmit('publish-form', async form => {
      const value = await request(api, {viewerId: form.elements.viewer.value, policy: readPolicy(form)});
      $('published-version').textContent = 'Published ' + badge(value).toLowerCase() + ' for ' + value.viewerId + '.';
      $('published-link').href = '/review/' + encodeURIComponent(value.id);
      $('published').hidden = false;
    });
    return;
  }
  $('review-identity').textContent = identity;
  $('review-avatar').textContent = initials(name);
  $('review-avatar').title = identity;
  attachCamera();
  attachKeys();
  attachControls();
  attachMutations();
  render(await request(reviewPath));
}

start().catch(error => notice(error.message, true));
window.addEventListener('pageshow', event => { if (event.persisted) location.reload(); });
