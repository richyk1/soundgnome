import { SvelteMap } from 'svelte/reactivity';
import { lookUpMatches } from './api';
import type { MatchLookupDto } from './types';

/**
 * Matches for the tracks on screen in Review. Rows report when they come into
 * and go out of view; one request covers them all. The server answers with
 * what it has saved, puts the rest at the front of its queue, and is asked
 * again until everything visible has an answer.
 */

/** Rows scrolling in together share a request. */
const GATHER_MS = 60;
const WAITING_MS = 1500;
const RETRYING_MS = 5000;

const results = new SvelteMap<number, MatchLookupDto | 'failed'>();
const visible = new Map<number, HTMLElement>();
let timer: ReturnType<typeof setTimeout> | undefined;
let asking = false;

/** A shown suggestion never changes under the pointer, so partial results are final here. */
function settled(id: number): boolean {
  const result = results.get(id);
  return !!result && result !== 'failed'
    && (result.state === 'ready' || result.candidates.length > 0);
}

function schedule(ms: number) {
  clearTimeout(timer);
  timer = setTimeout(ask, ms);
}

async function ask() {
  if (asking) return;
  const open = [...visible].filter(([id]) => !settled(id));
  if (open.length === 0) return;
  if (document.hidden) return schedule(RETRYING_MS);

  // Topmost first; rows just above the screen after the ones on it.
  const ids = open
    .map(([id, row]) => ({ id, top: row.getBoundingClientRect().top }))
    .sort((a, b) => Number(a.top < 0) - Number(b.top < 0) || a.top - b.top)
    .map(({ id }) => id);

  asking = true;
  let next = RETRYING_MS;
  try {
    for (const result of await lookUpMatches(ids)) {
      results.set(result.id, result);
      if (result.state === 'searching') next = WAITING_MS;
    }
  } catch {
    for (const id of ids) if (!results.has(id)) results.set(id, 'failed');
  } finally {
    asking = false;
  }
  // Rows that came into view meanwhile shouldn't wait for the slow pace.
  schedule([...visible.keys()].some((id) => !results.has(id)) ? GATHER_MS : next);
}

export const matchLookup = {
  get: (id: number) => results.get(id),

  /** Call when a row comes into view; call the result when it leaves. */
  watch(id: number, row: HTMLElement): () => void {
    visible.set(id, row);
    if (!settled(id) && !asking) schedule(GATHER_MS);
    return () => visible.delete(id);
  },

  async searchAgain(id: number) {
    results.delete(id);
    try {
      for (const result of await lookUpMatches([id], true)) results.set(result.id, result);
    } catch {
      results.set(id, 'failed');
    }
    schedule(WAITING_MS);
  },
};
