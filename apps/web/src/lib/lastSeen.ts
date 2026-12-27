// The last answer to everything that was looked at, for when the server is away.
// In IndexedDB, because the Cache API needs https.

const STORE = 'answers';
const KEEP = 500;

const wait = <T>(request: IDBRequest<T>) =>
  new Promise<T>((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });

let opening: Promise<IDBDatabase> | null = null;
function open(): Promise<IDBDatabase> {
  return (opening ??= new Promise((resolve, reject) => {
    const request = indexedDB.open('soundome-offline', 1);
    request.onupgradeneeded = () => request.result.createObjectStore(STORE, { keyPath: 'url' }).createIndex('at', 'at');
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  }));
}

/** Nothing about accounts and keys, and nothing that is only true for a moment. */
export const storable = (path: string) => !/^\/api\/(providers|ai|access|lastfm|sync|version)\b|stream/.test(path);

export async function remember(url: string, text: string): Promise<void> {
  try {
    const store = (await open()).transaction(STORE, 'readwrite').objectStore(STORE);
    store.put({ url, text, at: Date.now() });
    const extra = (await wait(store.count())) - KEEP;
    if (extra <= 0) return;
    const oldest = await wait(store.index('at').getAllKeys(null, extra));
    for (const key of oldest) store.delete(key);
  } catch {
    // Private windows can refuse it. Then there is just nothing to fall back on.
  }
}

export async function lastSeen(url: string): Promise<Response | null> {
  try {
    const store = (await open()).transaction(STORE).objectStore(STORE);
    const found = (await wait(store.get(url))) as { text: string } | undefined;
    return found ? new Response(found.text, { headers: { 'Content-Type': 'application/json' } }) : null;
  } catch {
    return null;
  }
}
