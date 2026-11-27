const $ = id => document.getElementById(id);
const api = '/api/review';
const home = location.pathname === '/review';
const snapshot = home ? null : location.pathname.split('/').at(-1);
let review;

function notice(text, error = false) {
  const node = $('status');
  node.textContent = text;
  node.classList.toggle('error', error);
  node.hidden = !text;
}

async function request(path, data) {
  const response = await fetch(path, data === undefined ? {} : {
    method: 'POST', headers: {'Content-Type': 'application/json'}, body: JSON.stringify(data),
  });
  if (!home && (response.status === 401 || response.status === 404)) {
    $('review').hidden = true;
    $('preview').removeAttribute('src');
    $('download').removeAttribute('href');
  }
  const payload = await response.json();
  if (!response.ok) throw new Error(payload.message || `Request failed (HTTP ${response.status})`);
  return payload;
}

function readPolicy(form) {
  return {
    allowComments: form.elements.comments.checked,
    allowDownload: form.elements.download.checked,
  };
}

function action(button, run) {
  return async event => {
    event.preventDefault();
    button.disabled = true;
    notice('');
    try { await run(); }
    catch (error) { notice(error.message, true); }
    finally { button.disabled = false; }
  };
}

function formAction(id, run) {
  const form = $(id);
  form.addEventListener('submit', action(form.querySelector('button'), () => run(form)));
}

function badge(value) {
  return `Version ${value.version}`;
}

function render(value) {
  review = value;
  $('review').hidden = false;
  $('review-title').textContent = review.title;
  $('version').textContent = badge(review);
  $('role').textContent = review.owner ? 'Owner' : 'Read-only viewer';
  $('revision').textContent = `Captured canvas revision ${review.sourceVersion}`;
  $('page-label').textContent = review.page;
  const image = $('preview');
  const preview = `${api}/${snapshot}/preview/${review.version}`;
  if (image.getAttribute('src') !== preview) {
    image.hidden = true;
    image.onload = () => { image.hidden = false; };
    image.onerror = () => notice('Preview unavailable. Reload to see the current snapshot.', true);
    image.src = preview;
  }

  const download = $('download');
  download.hidden = !review.canDownload;
  $('download-denied').hidden = review.canDownload;
  if (review.canDownload) download.href = `${api}/${snapshot}/download/${review.version}`;
  else download.removeAttribute('href');
  $('comment-form').hidden = !review.canComment;
  $('comments-denied').hidden = review.canComment;
  const list = $('comments');
  list.replaceChildren();
  for (const comment of review.comments) {
    const item = document.createElement('li');
    const header = document.createElement('strong');
    header.textContent = `${comment.author} · ${badge(comment)}`;
    const text = document.createElement('p');
    text.textContent = comment.text;
    item.append(header, text);
    list.append(item);
  }
  if (!list.children.length) {
    const item = document.createElement('li');
    item.textContent = 'No feedback yet.';
    list.append(item);
  }
  $('owner-tools').hidden = !review.owner;
  if (review.owner) {
    $('review-membership').textContent = `Invited account: ${review.viewerId}`;
    $('update-form').elements.comments.checked = review.policy.allowComments;
    $('update-form').elements.download.checked = review.policy.allowDownload;
  }
}

async function start() {
  const auth = await request('/api/auth/status');
  $('identity').textContent = `Signed in as ${auth.display_name}`;
  if (home) {
    $('publisher').hidden = false;
    formAction('publish-form', async form => {
      const value = await request(api, {viewerId: form.elements.viewer.value, policy: readPolicy(form)});
      $('published-version').textContent = `Published ${badge(value).toLowerCase()} for ${value.viewerId}.`;
      $('published-link').href = value.url;
      $('published').hidden = false;
    });
    return;
  }
  async function refresh() { render(await request(`${api}/${snapshot}`)); }
  await refresh();
  $('refresh').addEventListener('click', action($('refresh'), refresh));
  formAction('comment-form', async form => {
    render(await request(`${api}/${snapshot}/comment`, {version: review.version, text: form.elements.text.value}));
    form.reset();
    notice('Feedback posted.');
  });
  formAction('update-form', async form => {
    render(await request(`${api}/${snapshot}/update`, {version: review.version, policy: readPolicy(form)}));
    notice(`Published ${badge(review).toLowerCase()}. The link is unchanged.`);
  });
  $('revoke').addEventListener('click', action($('revoke'), async () => {
    await request(`${api}/${snapshot}/revoke`, {version: review.version});
    $('review').hidden = true;
    notice('Review link revoked. Future views and downloads are blocked.');
  }));
}

start().catch(error => notice(error.message, true));
window.addEventListener('pageshow', event => { if (event.persisted) location.reload(); });
