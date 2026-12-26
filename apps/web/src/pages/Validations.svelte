<!-- The Review tab of Data quality. -->
<script lang="ts">
  import { getPendingValidations, approveValidation, rejectValidation } from '../lib/api';
  import TrackCard from '../lib/TrackCard.svelte';
  import type { PendingValidationDto, PatchValidationBody } from '../lib/types';
  import { flip } from 'svelte/animate';
  import { untrack } from 'svelte';
  import { collapse, duration, roll } from '../lib/motion';

  interface Props {
    /** A track was added to the library or removed. */
    onReviewed?: () => void;
  }
  let { onReviewed }: Props = $props();

  type Tab = 'check' | 'no_match' | 'drm';

  let tracks: PendingValidationDto[] = $state([]);
  let loading = $state(true);
  let refreshing = $state(false);
  let error: string | null = $state(null);
  let search = $state('');
  let activeTab: Tab = $state('check');

  // The no-match queue holds well over a thousand tracks; drawing them all at
  // once makes every tab switch slow, so the list grows as the owner asks.
  const PAGE = 100;
  let limit = $state(PAGE);

  // Tracks the owner just dealt with. Only those collapse out of the list; rows
  // that merely leave because of a filter or a tab change disappear at once.
  const dealtWith = new Set<number>();

  // ── Grouped by what is wrong ───────────────────────────────────────────────
  let checkTracks = $derived(
    tracks.filter(
      (t) =>
        t.validation_reason === 'metadata_partial_match' ||
        t.validation_reason === 'audio_duration_mismatch',
    ),
  );
  let noMatchTracks = $derived(tracks.filter((t) => t.validation_reason === 'metadata_no_match'));
  let drmTracks = $derived(tracks.filter((t) => t.validation_reason === 'soundcloud_drm_protected'));

  let activeTracks = $derived(
    activeTab === 'check' ? checkTracks : activeTab === 'no_match' ? noMatchTracks : drmTracks,
  );

  let filteredTracks = $derived(
    search.trim() === ''
      ? activeTracks
      : activeTracks.filter((t) => {
          const q = search.trim().toLowerCase();
          return (
            t.title.toLowerCase().includes(q) ||
            t.artists.some((a) => a.name.toLowerCase().includes(q)) ||
            (t.album?.title.toLowerCase().includes(q) ?? false)
          );
        }),
  );

  let shownTracks = $derived(filteredTracks.slice(0, limit));

  const tabs: { id: Tab; label: string; hint: string }[] = [
    {
      id: 'check',
      label: 'Possible match',
      hint: 'A match was found for these tracks, but not one certain enough to apply on its own.',
    },
    {
      id: 'no_match',
      label: 'No match',
      hint: 'Nothing matched these tracks. Add them as they are, or fix the details first.',
    },
    {
      id: 'drm',
      label: 'Blocked',
      hint: 'SoundCloud blocks these downloads. Find a version on YouTube to download instead.',
    },
  ];
  let counts = $derived({
    check: checkTracks.length,
    no_match: noMatchTracks.length,
    drm: drmTracks.length,
  });

  // ── Load ───────────────────────────────────────────────────────────────────
  async function load() {
    if (untrack(() => tracks.length) > 0) refreshing = true;
    else loading = true;
    error = null;
    try {
      tracks = await getPendingValidations();
    } catch (e: unknown) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
      refreshing = false;
    }
  }

  $effect(() => {
    load();
  });

  function pick(tab: Tab) {
    activeTab = tab;
    search = '';
    limit = PAGE;
  }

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
  }
</script>

<div class="validations-page">
  {#if error}
    <div class="callout callout-error" role="alert">
      <i class="pxi pxi-square-alert" aria-hidden="true"></i>
      <div class="callout-body">
        <strong>Couldn't load the tracks to review.</strong>
      </div>
      <button class="btn-secondary btn-sm" onclick={load}>Try again</button>
    </div>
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
  {:else if tracks.length === 0}
    {#if !error}
      <div class="empty">
        <p class="empty-title">Nothing to review</p>
      </div>
    {/if}
  {:else}
    <div class="toolbar">
      <div class="filter-group" role="group" aria-label="Why tracks need review">
        {#each tabs as t (t.id)}
          <button
            class="filter-btn"
            class:active={activeTab === t.id}
            aria-pressed={activeTab === t.id}
            onclick={() => pick(t.id)}
          >
            {t.label}
            <span class="tab-count" use:roll={counts[t.id]}>{counts[t.id]}</span>
          </button>
        {/each}
      </div>
      <button class="btn-secondary btn-sm refresh" onclick={load} disabled={refreshing}>
        {#if refreshing}<i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Refreshing…{:else}Refresh{/if}
      </button>
    </div>

    <p class="tab-hint">{tabs.find((t) => t.id === activeTab)?.hint}</p>

    {#if activeTracks.length > 0}
      <div class="filter-row">
        <div class="search-field">
          <i class="pxi pxi-search field-icon" aria-hidden="true"></i>
          <input
            type="search"
            class="search"
            placeholder="Search these tracks"
            bind:value={search}
            oninput={() => (limit = PAGE)}
            autocomplete="off"
            spellcheck="false"
            aria-label="Search these tracks"
          />
        </div>
        {#if search.trim() !== ''}
          <p class="list-count">{filteredTracks.length} of {activeTracks.length}</p>
        {/if}
      </div>
    {/if}

    {#if activeTracks.length === 0}
      <div class="empty">
        <p class="empty-title">Nothing left here</p>
      </div>
    {:else if filteredTracks.length === 0}
      <div class="empty">
        <p class="empty-title">No tracks match "{search.trim()}"</p>
      </div>
    {:else}
      {#key activeTab}
        <ul class="track-list" role="list">
          {#each shownTracks as track (track.id)}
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
        {#if filteredTracks.length > limit}
          <button type="button" class="more" onclick={() => (limit += PAGE)}>
            Show {Math.min(PAGE, filteredTracks.length - limit)} more
            <span class="more-left">{filteredTracks.length - limit} left</span>
          </button>
        {/if}
      {/key}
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

  .more {
    align-self: flex-start;
    display: inline-flex;
    align-items: baseline;
    gap: 10px;
    min-height: 40px;
    padding: 0 14px;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-control);
    background: none;
    color: var(--text);
    font: inherit;
    font-size: 13px;
    font-weight: 500;
    cursor: pointer;
  }
  .more:hover { background: var(--surface-2); color: var(--text-bright); }
  .more-left { font-weight: 400; font-variant-numeric: tabular-nums; color: var(--muted-2); }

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
    .more { min-height: 44px; }
    .sk-cover { width: 48px; height: 48px; }
  }
</style>
