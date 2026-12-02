const database = 'openpencil-bundled-comments';
const bucket = 'libraries';
const record = 'starter-v1';
const limit = 256 * 1024;

function bounded(value) {
  if (value === undefined) return null;
  if (typeof value !== 'string' || value.length > limit
      || new TextEncoder().encode(value).byteLength > limit) {
    throw new Error('Invalid local library comment store');
  }
  return value;
}

function open() {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(database, 1);
    let expired = false;
    const alarm = setTimeout(() => {
      expired = true;
      reject(new Error('Local library comments unavailable'));
    }, 5000);
    request.onupgradeneeded = () => request.result.createObjectStore(bucket);
    request.onblocked = request.onerror = () => {
      expired = true;
      clearTimeout(alarm);
      reject(new Error('Local library comments unavailable'));
    };
    request.onsuccess = () => {
      clearTimeout(alarm);
      if (expired) request.result.close();
      else resolve(request.result);
    };
  });
}

async function usingStore(mode, callback) {
  const db = await open();
  try {
    return await new Promise((resolve, reject) => {
      const tx = db.transaction(bucket, mode);
      const store = tx.objectStore(bucket);
      const get = store.get(record);
      let result;
      let failure;
      const alarm = setTimeout(() => {
        try { tx.abort(); } catch (_) { /* The transaction has ended. */ }
        reject(new Error('Local library comments timed out'));
      }, 5000);
      tx.oncomplete = () => { clearTimeout(alarm); resolve(result); };
      tx.onabort = () => {
        clearTimeout(alarm);
        reject(failure ?? tx.error ?? new Error('Local library comments unavailable'));
      };
      get.onsuccess = () => {
        try { result = callback(store, bounded(get.result)); }
        catch (error) { failure = error; tx.abort(); }
      };
    });
  } finally {
    db.close();
  }
}

export function readBundledComments() {
  return usingStore('readonly', (_, current) => current);
}

// The comparison and write are one readwrite transaction. Two library tabs
// that read the same baseline cannot race into a last-writer-wins overwrite.
// Rust supplies the bytes of a successfully validated baseline, or null for
// a record that was absent, never for a failed read.
export function saveBundledComments(expected, value) {
  return usingStore('readwrite', (store, current) => {
    if (current !== expected) return false;
    if (bounded(value) === null) throw new Error('Missing library comments');
    store.put(value, record);
    return true;
  });
}
