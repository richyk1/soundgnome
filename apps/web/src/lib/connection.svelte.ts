// Whether the server can be reached, and what happens while it can't: pages show what
// was last seen, and changes wait in the outbox until it is back.

import { lastSeen, remember, storable } from './lastSeen';
import { add, remove, waiting, type Change } from './outbox';
import { toasts } from './toasts.svelte';

export const connection = $state({ down: false });
/** Sent on `window` when the server answers again and has every waiting change. */
export const BACK = 'soundome:back';

const API = '/api';
/** A proxy in front of the server says this when the server itself is away. */
const GATEWAY = new Set([502, 503, 504, 521, 522, 523, 530]);
const ASK_MS = 2_000;
const TIMEOUT_MS = 5_000;
/** Whether the server refused a change because it is done already: what had to go is
 *  gone. An approval or a like for something that is gone was not saved. */
const doneBefore = (change: Change, message = '') =>
  (change.method === 'DELETE' || change.method === 'POST') && /not found|not pending/i.test(message);

let network: typeof fetch = (...args) => window.fetch(...args);
/** Changes this tab is sending right now. */
const inFlight = new Set<string>();
let asking: Promise<void> | null = null;
let sending: Promise<void> | null = null;

// ── Is it there? ─────────────────────────────────────────────────────────────

async function answers(): Promise<boolean> {
  try {
    const res = await network(`${API}/version`, { cache: 'no-store', redirect: 'manual', signal: AbortSignal.timeout(TIMEOUT_MS) });
    // A redirect goes to the login page: the way to the server is open.
    return !GATEWAY.has(res.status);
  } catch {
    return false;
  }
}

const count = (n: number) => `${n} ${n === 1 ? 'change' : 'changes'}`;

function tellDown() {
  const n = waiting().length;
  toasts.show({
    id: 'connection',
    kind: 'offline',
    text: "You're offline",
    detail: n > 0
      ? `${count(n)} saved here. ${n === 1 ? "It's" : "They're"} sent when the server is back.`
      : "The server can't be reached. You can keep going; changes are sent when it's back.",
    short: n > 0 ? `Offline · ${count(n)} waiting` : 'Offline',
  }, true);
  document.documentElement.toggleAttribute('data-offline', true);
}

/** A request failed. Ask until the server answers, then send what is waiting. */
function check(): Promise<void> {
  return (asking ??= (async () => {
    while (!(await answers())) {
      if (!connection.down) {
        connection.down = true;
        tellDown();
      }
      await nextTry();
    }
    const wasDown = connection.down;
    connection.down = false;
    document.documentElement.toggleAttribute('data-offline', false);
    asking = null;
    await send(wasDown);
  })());
}

/** The next moment worth asking: soon, or at once when the device is back. */
function nextTry(): Promise<void> {
  return new Promise((resolve) => {
    const go = () => {
      clearTimeout(timer);
      window.removeEventListener('online', go);
      document.removeEventListener('visibilitychange', seen);
      resolve();
    };
    const seen = () => { if (!document.hidden) go(); };
    const timer = setTimeout(go, ASK_MS);
    window.addEventListener('online', go);
    document.addEventListener('visibilitychange', seen);
  });
}

// ── Changes ──────────────────────────────────────────────────────────────────

const request = (change: Change) =>
  network(API + change.path, {
    method: change.method,
    keepalive: true,
    ...(change.body && { headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(change.body) }),
  });

/**
 * Sends a change, or keeps it for later. `null` means it is waiting, or was done
 * already: go on as if it was saved. Only for changes that do no harm when they arrive twice.
 */
export async function keep(method: string, path: string, body?: Record<string, unknown>): Promise<Response | null> {
  const behind = connection.down || waiting().some((c) => !inFlight.has(c.id));
  const change = add(method, path, body);
  if (behind) {
    if (connection.down) tellDown();
    else void check();
    return null;
  }
  inFlight.add(change.id);
  try {
    const res = await request(change);
    if (!GATEWAY.has(res.status)) {
      remove(change.id);
      if (res.ok) return res;
      const reply = (await res.clone().json().catch(() => null)) as { message?: string } | null;
      return doneBefore(change, reply?.message) ? null : res;
    }
  } catch {
    // No answer. It may have arrived, so it is sent again.
  } finally {
    inFlight.delete(change.id);
  }
  void check();
  return null;
}

/**
 * Resolves once the server has every change made before this, or can't be reached. A
 * list fetched earlier would still ask about them: a refresh sends the last answers
 * while the new page loads.
 */
export async function settled(): Promise<void> {
  if (waiting().length === 0 || connection.down) return;
  const away = new Promise<void>((resolve) => {
    const stop = $effect.root(() => {
      $effect(() => {
        if (!connection.down) return;
        resolve();
        stop();
      });
    });
  });
  await Promise.race([check().then(() => sending), away]);
}

/** One entry can take over another's audio and keep its own number: see `keepCopy`. */
function follow(change: Change, moved: Map<unknown, number>): Change {
  if (!change.path.startsWith('/data-quality/copies')) return change;
  const at = (id: unknown): unknown => (moved.has(id) ? at(moved.get(id)) : id);
  if (Array.isArray(change.body?.ids)) return { ...change, body: { ids: [...new Set(change.body.ids.map(at))] } };
  return { ...change, body: { keep: at(change.body?.keep), remove: at(change.body?.remove) } };
}

/** Sends what is waiting, oldest first. */
function send(wasDown: boolean): Promise<void> {
  return (sending ??= (async () => {
    const total = waiting().length;
    if (wasDown && total > 0) {
      toasts.show({ id: 'connection', kind: 'success', text: "You're back online", detail: `Saving ${count(total)}.` }, true);
    }
    let saved = 0;
    let failed = 0;
    const moved = new Map<unknown, number>();
    let next: Change | undefined;
    while ((next = waiting().find((c) => !inFlight.has(c.id)))) {
      const change = follow(next, moved);
      let res: Response;
      try {
        res = await request(change);
      } catch {
        res = new Response(null, { status: 503 });
      }
      if (GATEWAY.has(res.status)) {
        sending = null;
        void check();
        return;
      }
      remove(next.id);
      const reply = (await res.json().catch(() => null)) as { id?: number; message?: string } | null;
      if (res.ok || doneBefore(change, reply?.message)) saved += 1;
      else failed += 1;
      if (res.ok && reply?.id !== undefined && change.path.startsWith('/data-quality/copies')) {
        const { keep: kept, remove: removed } = change.body as { keep: number; remove: number };
        moved.set(reply.id === kept ? removed : kept, reply.id);
      }
    }
    sending = null;
    if (failed > 0) {
      toasts.show({ id: 'unsaved', kind: 'error', text: `Couldn't save ${count(failed)}`, detail: "The server didn't accept them. Nothing was changed there." }, true);
    }
    if (wasDown) {
      toasts.show({ id: 'connection', kind: 'success', text: "You're back online", detail: saved > 0 ? `${count(saved)} saved.` : undefined });
    }
    window.dispatchEvent(new Event(BACK));
  })());
}

// ── Reading ──────────────────────────────────────────────────────────────────

async function read(input: RequestInfo | URL, init: RequestInit | undefined, key: string, path: string): Promise<Response> {
  try {
    const res = await network(input, init);
    if (!GATEWAY.has(res.status)) {
      if (res.ok && storable(path) && res.headers.get('content-type')?.includes('json')) {
        void res.clone().text().then((text) => remember(key, text), () => {});
      }
      return res;
    }
    void check();
    return (await lastSeen(key)) ?? res;
  } catch (error) {
    if (init?.signal?.aborted) throw error;
    void check();
    const seen = await lastSeen(key);
    if (seen) return seen;
    throw error;
  }
}

/** Starts watching. Every request to the server goes through here from now on. */
export function installConnection() {
  network = window.fetch.bind(window);
  window.fetch = (input, init) => {
    const url = new URL(input instanceof Request ? input.url : input, location.href);
    const method = (init?.method ?? (input instanceof Request ? input.method : 'GET')).toUpperCase();
    const looksUp = method === 'POST' && url.pathname === `${API}/validations/matches`;
    if (url.origin !== location.origin || !url.pathname.startsWith(`${API}/`)) return network(input, init);
    if (method === 'GET' || looksUp) {
      return read(input, init, url.pathname + url.search + (looksUp ? String(init?.body) : ''), url.pathname);
    }
    return network(input, init).then(
      (res) => { if (GATEWAY.has(res.status)) void check(); return res; },
      (error: unknown) => { if (!init?.signal?.aborted) void check(); throw error; },
    );
  };
  window.addEventListener('offline', () => void check());
  // Left behind by a closed tab.
  if (waiting().length > 0) void check();
}
