// Changes on their way to the server. Each is written down before it is sent, so it
// survives a lost connection, a closed tab and a refresh, and is sent in order.

export interface Change {
  id: string;
  method: string;
  /** Under /api. */
  path: string;
  body?: Record<string, unknown>;
}

const KEY = 'soundome.outbox';

export function waiting(): Change[] {
  try {
    return (JSON.parse(localStorage.getItem(KEY) ?? '[]') as Change[] | null) ?? [];
  } catch {
    return [];
  }
}

function save(changes: Change[]) {
  try {
    localStorage.setItem(KEY, JSON.stringify(changes));
  } catch {
    // Storage is blocked: it is still sent, but not remembered.
  }
}

export function add(method: string, path: string, body?: Record<string, unknown>): Change {
  const change = { id: `${Date.now()}-${Math.random().toString(36).slice(2)}`, method, path, body };
  // Of a rating only the last one counts.
  const others = method === 'PUT' ? waiting().filter((c) => c.method !== method || c.path !== path) : waiting();
  save([...others, change]);
  return change;
}

export const remove = (id: string) => save(waiting().filter((c) => c.id !== id));

/** Tracks with an answer that the server may not know yet. */
export function answeredTracks(): Set<number> {
  const ids = new Set<number>();
  for (const { path, body } of waiting()) {
    const track = /^\/validations\/(\d+)$/.exec(path)?.[1];
    if (track) ids.add(+track);
    if (path === '/validations/sure/approve' || path === '/data-quality/copies/remove') for (const id of (body?.ids as number[] | undefined) ?? []) ids.add(id);
    if (path === '/data-quality/copies/keep') ids.add(body?.remove as number);
  }
  return ids;
}
