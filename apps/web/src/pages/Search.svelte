<script lang="ts">
  import { onMount, getContext, setContext } from 'svelte';
  import { lib, LIBRARY_PLAYER, createLibraryPlayer } from '../lib/library/store.svelte';
  import { entityCache } from '../lib/library/entityCache.svelte';
  import { GLOBAL_PLAYER, type GlobalPlayer } from '../lib/player';
  import { getTracksPage } from '../lib/api';
  import TrackTable from '../lib/library/TrackTable.svelte';
  import { roll } from '../lib/motion';
  import type { LibraryTrackDto } from '../lib/types';

  let q = $state('');
  let resultIds: number[] = $state([]);
  let total = $state(0);
  let searching = $state(false);
  let abort: AbortController | null = null;
  let timer: ReturnType<typeof setTimeout> | null = null;

  let results = $derived(
    resultIds
      .map((id) => entityCache.getTrack(id))
      .filter((t): t is LibraryTrackDto => t !== undefined),
  );

  async function runSearch(query: string) {
    abort?.abort();
    const trimmed = query.trim();
    if (!trimmed) {
      resultIds = [];
      total = 0;
      searching = false;
      return;
    }
    abort = new AbortController();
    const signal = abort.signal;
    searching = true;
    try {
      const res = await getTracksPage({ page: 1, pageSize: 100, q: trimmed, filter: 'ok', signal });
      if (signal.aborted) return;
      entityCache.upsertTracks(res.items);
      resultIds = res.items.map((t) => t.id);
      total = res.total;
    } catch (e) {
      if (e instanceof DOMException && e.name === 'AbortError') return;
    } finally {
      if (!signal.aborted) searching = false;
    }
  }

  function onQueryInput(v: string) {
    q = v;
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => { void runSearch(v); }, 200);
  }

  // Share the app-wide player via the same bridge the Library uses.
  const player = getContext<GlobalPlayer>(GLOBAL_PLAYER);
  setContext(LIBRARY_PLAYER, createLibraryPlayer(player, () => results));

  onMount(() => {
    void lib.loadCounts();
    return () => {
      abort?.abort();
      if (timer) clearTimeout(timer);
    };
  });
</script>

<div class="search-page">
  <header class="page-head">
    <h1>Search</h1>
  </header>

  <div class="search-head">
    <i class="pxi pxi-search field-icon" aria-hidden="true"></i>
    <input
      type="search"
      class="search search-input"
      placeholder="Search tracks"
      aria-label="Search tracks"
      autocomplete="off"
      spellcheck="false"
      value={q}
      oninput={(e) => onQueryInput(e.currentTarget.value)}
    />
    {#if q}
      <button type="button" class="clear" onclick={() => onQueryInput('')} aria-label="Clear search">
        <i class="pxi pxi-close" aria-hidden="true"></i>
      </button>
    {/if}
  </div>

  {#if !q.trim()}
    <!-- Nothing to show until there is a query. -->
  {:else if searching && results.length === 0}
    <div class="empty">
      <i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>
      <p class="empty-hint">Searching…</p>
    </div>
  {:else if results.length === 0}
    <div class="empty">
      <i class="pxi pxi-search" aria-hidden="true"></i>
      <p class="empty-title">Nothing found for "{q.trim()}".</p>
    </div>
  {:else}
    <section class="group" aria-label="Search results">
      <p class="result-count" aria-live="polite"><span use:roll={total}>{total}</span> {total === 1 ? 'track' : 'tracks'}</p>
      <TrackTable tracks={results} showAlbumCol={true} />
    </section>
  {/if}
</div>

<style>
  .search-page {
    padding: var(--space-page);
    display: flex;
    flex-direction: column;
    gap: 20px;
  }

  .page-head {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  h1 {
    margin: 0;
    font-size: 28px;
    font-weight: 600;
    line-height: 1.1;
    letter-spacing: -0.035em;
  }
  @media (min-width: 768px) {
    h1 { font-size: 32px; }
  }
  /* The input carries the global field look; icon and clear sit inside it. */
  .search-head {
    position: relative;
    min-width: 0;
  }
  .field-icon {
    position: absolute;
    top: 50%;
    left: 14px;
    margin-top: -8px;
    font-size: 16px;
    line-height: 1;
    color: var(--muted-2);
    pointer-events: none;
    transition: color var(--motion-fast) var(--ease-out);
  }
  .search-head:focus-within .field-icon { color: var(--accent); }
  .search-head .search-input.search {
    flex: none;
    width: 100%;
    max-width: none;
    min-height: 48px;
    padding-left: 40px;
    padding-right: 48px;
  }
  /* The page draws its own clear button. */
  .search-input::-webkit-search-cancel-button { appearance: none; display: none; }
  .clear {
    position: absolute;
    top: 50%;
    right: 4px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 40px;
    height: 40px;
    margin-top: -20px;
    padding: 0;
    border: none;
    border-radius: var(--radius-chip);
    background: none;
    color: var(--muted);
    font-size: 16px;
    cursor: pointer;
    transition: color var(--motion-fast) var(--ease-out), background-color var(--motion-fast) var(--ease-out);
  }
  .clear:hover { color: var(--text-bright); background: var(--surface-2); }

  /* ── Result groups ─────────────────────────────────────────────────────── */
  .group {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .result-count {
    margin: 0 0 4px;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--border);
    font-size: 13px;
    font-variant-numeric: tabular-nums;
    color: var(--muted);
  }
  .result-count span { display: inline-block; }

  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .search-input { min-height: 48px; }
    .clear { width: 44px; height: 44px; margin-top: -22px; right: 2px; }
  }
</style>
