const archive = '/pkg/assets/starter-library.op';
const maxArchiveBytes = 2 * 1024 * 1024;

// Invoke synchronously on the File action's trusted activation. No opener,
// parent messaging, source URL, editor state or daemon binding crosses over.
export function openBundledLibraryTab(locale) {
  const href = new URL('/', window.location.origin);
  href.searchParams.set('openpencil-library', 'starter');
  href.searchParams.set('locale', locale);
  const link = document.createElement('a');
  link.href = href.href;
  link.target = '_blank';
  link.rel = 'noopener noreferrer';
  link.click();
}

export async function fetchBundledLibrary() {
  const controller = new AbortController();
  const timeout = setTimeout(() => controller.abort(), 15_000);
  try {
    const response = await fetch(new URL(archive, window.location.origin), {
      mode: 'same-origin', credentials: 'omit', redirect: 'error', signal: controller.signal,
    });
    if (!response.ok || !response.body) throw new Error('Missing starter library');
    const length = Number(response.headers.get('Content-Length'));
    if (length > maxArchiveBytes) throw new Error('Starter library exceeds the archive limit');
    const reader = response.body.getReader();
    const decoder = new TextDecoder('utf-8', { fatal: true });
    const text = [];
    let seen = 0;
    try {
      for (;;) {
        const { value, done } = await reader.read();
        if (done) break;
        seen += value.byteLength;
        if (seen > maxArchiveBytes) throw new Error('Starter library exceeds the archive limit');
        text.push(decoder.decode(value, { stream: true }));
      }
      text.push(decoder.decode());
      if (!seen) throw new Error('Empty starter library');
      return text.join('');
    } finally {
      reader.releaseLock();
    }
  } finally {
    clearTimeout(timeout);
    controller.abort();
  }
}
