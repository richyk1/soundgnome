<!-- The Review tab of Data quality. -->
<script lang="ts">
  import { getPendingPage, approveValidation, rejectValidation } from '../lib/api';
  import SureMatches from '../lib/SureMatches.svelte';
  import TrackCard from '../lib/TrackCard.svelte';
  import type { PendingPageDto, PendingValidationDto, PatchValidationBody, ReviewGroup } from '../lib/types';
  import { debounce } from '../lib/utils/debounce';
  import { infiniteScroll } from '../lib/utils/infiniteScroll';
  import { flip } from 'svelte/animate';
  import { onMount } from 'svelte';
  import { collapse, duration, roll } from '../lib/motion';

  interface Props {
    /** A track was added to the library or removed. */
    onReviewed?: () => void;
  }
  let { onReviewed }: Props = $props();

  const PAGE = 50;

  let group: ReviewGroup = $state('possible');
  let tracks: PendingValidationDto[] = $state([]);
  /** Tracks matching the group and search when the list was loaded, minus those dealt with. */
  let total = $state(0);
  let counts: PendingPageDto['counts'] | null = $state(null);
  let more = $state(false);
  /** Tracks without a match the server is still checking again. */
  let rechecking = $state(0);
  let loading = $state(true);
  let refreshing = $state(false);
  let page: HTMLElement | undefined = $state();
  let loadingMore = $state(false);
  let error: string | null = $state(null);
  let search = $state('');
  /** The search `tracks` belongs to; the field may be ahead of it. */
  let searched = $state('');
  let latest = 0;
  /** Where the next page starts; its row may have been dealt with since. */
  let lastId: number | undefined;

  // Tracks the owner just dealt with. Only those collapse out of the list; rows
  // that merely leave because of a filter or a tab change disappear at once.
  const dealtWith = new Set<number>();

  // Tracks that joined this group since the list was loaded. They wait behind a
  // button: rows never appear under the pointer.
  let newTracks = $derived(
    counts && !loading && !error && searched === '' ? Math.max(0, counts[group] - total) : 0,
  );

  const groups: { id: ReviewGroup; label: string; hint: string }[] = [
    {
      id: 'possible',
      label: 'Possible match',
      hint: 'A match was found for these tracks, but not one certain enough to apply on its own.',
    },
    {
      id: 'no_match',
      label: 'No match',
      hint: 'Nothing matched these tracks. Add them as they are, or fix the details first.',
    },
    {
      id: 'blocked',
      label: 'Blocked',
      hint: 'SoundCloud blocks these downloads. Find a version on YouTube to download instead.',
    },
  ];

  // ── Load ───────────────────────────────────────────────────────────────────
  /** Replace the list. `limit` is larger than a page when refreshing what is shown. */
  async function load(limit = PAGE) {
    const request = ++latest;
    const term = search.trim();
    error = null;
    try {
      const next = await getPendingPage({ group, search: term, limit });
      if (request !== latest) return;
      tracks = next.items;
      lastId = next.items.at(-1)?.id;
      total = next.total;
      counts = next.counts;
      rechecking = next.rechecking;
      more = next.items.length === limit;
      searched = term;
    } catch (e: unknown) {
      if (request === latest) error = e instanceof Error ? e.message : String(e);
    } finally {
      if (request === latest) loading = refreshing = loadingMore = false;
    }
  }

  async function loadMore() {
    if (loading || refreshing || loadingMore || error || !more) return;
    const request = ++latest;
    loadingMore = true;
    try {
      const next = await getPendingPage({ group, search: searched, after: lastId, limit: PAGE });
      if (request !== latest) return;
      tracks = [...tracks, ...next.items];
      lastId = next.items.at(-1)?.id ?? lastId;
      more = next.items.length === PAGE;
      counts = next.counts;
      rechecking = next.rechecking;
    } catch (e: unknown) {
      if (request === latest) error = e instanceof Error ? e.message : String(e);
    } finally {
      if (request === latest) loadingMore = false;
    }
  }

  function refresh() {
    refreshing = tracks.length > 0;
    loading = !refreshing;
    void load(Math.min(500, Math.max(PAGE, tracks.length + newTracks)));
  }

  /** Keep the numbers current while the server checks tracks again. */
  async function updateCounts() {
    if (document.hidden || !page?.offsetParent || rechecking === 0 || loading || refreshing) return;
    const request = latest;
    try {
      const current = await getPendingPage({ group, limit: 1 });
      if (request !== latest) return;
      counts = current.counts;
      rechecking = current.rechecking;
    } catch {
      // The next round will do.
    }
  }

  onMount(() => {
    void load();
    const timer = setInterval(() => void updateCounts(), 20_000);
    return () => clearInterval(timer);
  });

  function pick(next: ReviewGroup) {
    if (next === group) return;
    group = next;
    search = '';
    tracks = [];
    loading = true;
    void load();
  }

  const onSearch = debounce(() => void load(), 200);

  // ── Handlers ──────────────────────────────────────────────────────────────
  // These throw on failure; the row catches it, keeps itself in the list and
  // says why. The row leaves only after it reports it is done.
  async function handleApprove(id: number, patch: PatchValidationBody) {
    await approveValidation(id, patch);
    onReviewed?.();
  }

  async function handleReject(id: number) {
    await rejectValidation(id);
    onReviewed?.();
  }

  function handleResolved(id: number) {
    dealtWith.add(id);
    tracks = tracks.filter((t) => t.id !== id);
    total -= 1;
    if (counts) counts[group] -= 1;
    if (tracks.length === 0) void loadMore();
  }
</script>

<div class="validations-page" bind:this={page}>
  {#if error}
    <div class="callout callout-error" role="alert">
      <i class="pxi pxi-square-alert" aria-hidden="true"></i>
      <div class="callout-body">
        <strong>Couldn't load the tracks to review.</strong>
      </div>
      <button class="btn-secondary btn-sm" onclick={refresh}>Try again</button>
    </div>
  {/if}

  {#if counts && counts.possible + counts.no_match + counts.blocked === 0}
    <div class="empty">
      <p class="empty-title">Nothing to review</p>
    </div>
  {:else}
    {#if counts}
      <div class="toolbar">
        <div class="filter-group" role="group" aria-label="Why tracks need review">
          {#each groups as g (g.id)}
            <button
              class="filter-btn"
              class:active={group === g.id}
              aria-pressed={group === g.id}
              onclick={() => pick(g.id)}
            >
              {g.label}
              <span class="tab-count" use:roll={counts[g.id]}>{counts[g.id]}</span>
            </button>
          {/each}
        </div>
        <button class="btn-secondary btn-sm refresh" onclick={refresh} disabled={loading || refreshing}>
          {#if refreshing}<i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Refreshing…{:else}Refresh{/if}
        </button>
      </div>

      <p class="tab-hint">
        {groups.find((g) => g.id === group)?.hint}
        {#if group === 'no_match' && rechecking > 0}
          Checking them by sound in the background, <span class="num" use:roll={rechecking}>{rechecking.toLocaleString()}</span> left. Any with a match move to Possible match.
        {/if}
      </p>

      <div hidden={group !== 'possible'}>
        <SureMatches version={counts.possible} onAdded={() => { onReviewed?.(); refresh(); }} />
      </div>

      {#if counts[group] > 0}
        <div class="filter-row">
          <div class="search-field">
            <i class="pxi pxi-search field-icon" aria-hidden="true"></i>
            <input
              type="search"
              class="search"
              placeholder="Search these tracks"
              bind:value={search}
              oninput={onSearch}
              autocomplete="off"
              spellcheck="false"
              aria-label="Search these tracks"
            />
          </div>
          {#if searched && !loading}
            <p class="list-count">{total} of {counts[group]}</p>
          {/if}
        </div>
      {/if}
    {/if}

    {#if newTracks > 0}
      <button class="btn-secondary btn-sm show-new" onclick={refresh} disabled={refreshing}>
        Show {newTracks} new
      </button>
    {/if}

    {#if loading}
      <ul class="skeleton-list" aria-hidden="true">
        {#each { length: 4 } as _}
          <li class="skeleton-row">
            <span class="sk sk-cover"></span>
            <div class="sk-lines">
              <span class="sk sk-title"></span>
              <span class="sk sk-sub"></span>
            </div>
          </li>
        {/each}
      </ul>
    {:else if tracks.length > 0}
      {#key group}
        <ul class="track-list" role="list">
          {#each tracks as track (track.id)}
            <li
              animate:flip={{ duration: duration(220) }}
              out:collapse={{ ms: dealtWith.has(track.id) ? 200 : 0 }}
            >
              <TrackCard
                {track}
                onApprove={handleApprove}
                onReject={handleReject}
                onResolved={handleResolved}
              />
            </li>
          {/each}
        </ul>
        {#if more}
          <!-- Recreated per page: an observer only fires when it comes into view. -->
          {#key tracks.length}
            <div class="load-more" use:infiniteScroll={() => void loadMore()} role="status">
              {#if loadingMore}<i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Loading more{/if}
            </div>
          {/key}
        {/if}
      {/key}
    {:else if !error && !loadingMore}
      <div class="empty">
        <p class="empty-title">{searched ? `No tracks match "${searched}"` : 'Nothing left here'}</p>
      </div>
    {/if}
  {/if}
</div>

<style>
  .validations-page {
    width: 100%;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .toolbar { margin-bottom: 0; }
  .refresh { margin-left: auto; }
  .tab-count {
    font-variant-numeric: tabular-nums;
    color: var(--muted-2);
  }
  .tab-hint {
    margin: 0;
    max-width: 64ch;
    font-size: 14px;
    line-height: 1.45;
    color: var(--muted);
  }

  .filter-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px 16px;
  }
  .search-field {
    position: relative;
    flex: 1 1 260px;
    min-width: 0;
    max-width: 360px;
  }
  .field-icon {
    position: absolute;
    top: 50%;
    left: 12px;
    margin-top: -8px;
    font-size: 16px;
    line-height: 1;
    color: var(--muted-2);
    pointer-events: none;
    transition: color var(--motion-fast) var(--ease-out);
  }
  .search-field:focus-within .field-icon { color: var(--accent); }
  .search-field input.search { max-width: none; padding-left: 36px; }
  .list-count {
    margin: 0;
    font-size: 13px;
    font-variant-numeric: tabular-nums;
    color: var(--muted-2);
  }

  /* Tracks are rows split by hairlines, not cards. */
  .track-list {
    list-style: none;
    padding: 0;
    margin: 0;
  }

  .show-new { align-self: flex-start; }
  .num { display: inline-block; font-variant-numeric: tabular-nums; }
  .load-more {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 44px;
    font-size: 13px;
    color: var(--muted);
  }

  .empty { padding: 56px 16px; }

  .skeleton-list {
    list-style: none;
    padding: 0;
    margin: 0;
  }
  .skeleton-row {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 20px 0;
    border-bottom: 1px solid var(--border-soft);
  }
  .sk-cover { flex-shrink: 0; width: 56px; height: 56px; border-radius: var(--radius-control); }
  .sk-lines { flex: 1; display: flex; flex-direction: column; gap: 10px; }
  .sk-title { width: 42%; height: 14px; }
  .sk-sub { width: 26%; height: 12px; }

  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    /* Let Refresh share the last row of wrapped filters. */
    .toolbar { gap: 4px; }
    .filter-group { display: contents; }
    .search-field { max-width: none; flex-basis: 100%; }
    .search-field input.search { min-height: 44px; }
    .sk-cover { width: 48px; height: 48px; }
  }
</style>
