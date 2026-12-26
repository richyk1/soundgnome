<script lang="ts">
  import LoadError from './LoadError.svelte';
  import { getContext } from 'svelte';
  import { lib, LIBRARY_PLAYER, type LibraryPlayer, type TrackSortBy } from './store.svelte';
  import TrackTable from './TrackTable.svelte';
  import QualityBadge from './QualityBadge.svelte';
  import CardActions from './CardActions.svelte';
  import CardPlay from './CardPlay.svelte';
  import ViewToggle from './ViewToggle.svelte';
  import LibraryOptions from './LibraryOptions.svelte';
  import SortDropdown from './SortDropdown.svelte';
  import PixelCover from '../PixelCover.svelte';
  import { trackCoverSeed } from '../pixel-art';
  import { roll } from '../motion';
  import { phone } from '../viewport.svelte';
  import { infiniteScroll } from '../utils/infiniteScroll';

  const player = getContext<LibraryPlayer | undefined>(LIBRARY_PLAYER);

  const sortOptions: { value: TrackSortBy; label: string }[] = [
    { value: 'title', label: 'Title' },
    { value: 'artist', label: 'Artist' },
    { value: 'duration', label: 'Duration' },
  ];

  function coverUrl(src: string | null): string | null {
    return src && /^(https?:\/\/|\/)/.test(src) ? src : null;
  }

  // A count is shown only as the answer to a search or filter; the sidebar has the total.
  const narrowed = $derived(lib.trackSearch.trim() !== '' || lib.trackFilter !== 'all');
</script>

{#if lib.tracksLoading}
  <p class="status"><i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i> Loading…</p>
{:else if lib.tracksError}
  <LoadError what="tracks" onRetry={lib.handleRefresh} />
{:else}
  <LibraryOptions>
    {#snippet search()}
      <i class="pxi pxi-search" aria-hidden="true"></i>
      <input type="search" class="search" aria-label="Search tracks or artists" placeholder="Search tracks or artists" bind:value={lib.trackSearch} />
    {/snippet}
    {#snippet children()}
      <div class="opt-row filter-group" role="group" aria-label="Filter tracks">
        <button class="filter-btn" class:active={lib.trackFilter === 'all'} aria-pressed={lib.trackFilter === 'all'} onclick={() => (lib.trackFilter = 'all')}>All</button>
        <button class="filter-btn" class:active={lib.trackFilter === 'review'} aria-pressed={lib.trackFilter === 'review'} onclick={() => (lib.trackFilter = 'review')}>
          Needs review
        </button>
        <button class="filter-btn" class:active={lib.trackFilter === 'lossless'} aria-pressed={lib.trackFilter === 'lossless'} onclick={() => (lib.trackFilter = 'lossless')}>Lossless</button>
        <button class="filter-btn" class:active={lib.trackFilter === 'liked'} aria-pressed={lib.trackFilter === 'liked'} onclick={() => (lib.trackFilter = 'liked')}>Liked</button>
      </div>
      <div class="opt-row tools">
        <SortDropdown
          value={lib.tracksSortBy}
          direction={lib.tracksSortDir}
          options={sortOptions}
          onChange={(val) => (lib.tracksSortBy = val as TrackSortBy)}
          onDirectionChange={(dir) => (lib.tracksSortDir = dir)}
        />
        <ViewToggle value={lib.tracksView} onChange={(v) => (lib.tracksView = v)} />
      </div>
      {#if narrowed}<span class="count" use:roll={lib.tracksTotal}>{lib.tracksTotal} track{lib.tracksTotal !== 1 ? 's' : ''}</span>{/if}
    {/snippet}
  </LibraryOptions>

  {#if lib.hiddenReviewMatches > 0}
    <p class="review-hint">
      {lib.hiddenReviewMatches} more {lib.hiddenReviewMatches === 1 ? 'match is' : 'matches are'} waiting for review.
      <button class="link-btn" onclick={() => (lib.trackFilter = 'review')}>Show {lib.hiddenReviewMatches === 1 ? 'it' : 'them'}</button>
    </p>
  {/if}

  {#if lib.tracksView === 'list'}
    <TrackTable tracks={lib.filteredTracks} showAlbumCol={true} />
  {:else}
    <div class="card-grid">
      {#each lib.filteredTracks as t (t.id)}
        <div class="card"
          role="group" aria-label={t.title}
          class:warn-border={t.needs_validation}
          class:unavailable={t.needs_validation || !t.file_path}
          class:playing={player?.isCurrent(t.id)}
          onmouseenter={() => (lib.hoveredItem = { type: 'track', id: t.id })}
          onmouseleave={() => (lib.hoveredItem = null)}>
          <div class="cover-wrap">
            <PixelCover size="large" src={coverUrl(t.cover)} seed={trackCoverSeed(t)} alt={t.title} />
          </div>
          {#if player}
            <CardPlay
              label={`${player.isPlaying(t.id) ? 'Pause' : 'Play'} ${t.title}`}
              playing={player.isPlaying(t.id)}
              disabled={!t.file_path}
              title={t.file_path ? undefined : 'Not downloaded yet'}
              onclick={() => player?.play(t, lib.filteredTracks)}
            />
          {/if}
          <div class="card-body">
            <div class="card-head">
              <div class="card-title" title={t.title}>
                {#if player?.isCurrent(t.id)}<i class="pxi pxi-volume-3 live-glyph" aria-hidden="true"></i>{/if}{t.title}
              </div>
              <!-- Phones: rate in Now Playing, edit on desktop; nothing else to offer here. -->
              {#if !phone.current}
                <CardActions title={t.title} actions={[
                  { label: t.rating === 'liked' ? 'Remove like' : 'Like track', pressed: t.rating === 'liked', onSelect: () => lib.setRating(t, t.rating === 'liked' ? null : 'liked') },
                  { label: t.rating === 'disliked' ? 'Remove dislike' : 'Dislike track', pressed: t.rating === 'disliked', onSelect: () => lib.setRating(t, t.rating === 'disliked' ? null : 'disliked') },
                  { label: 'Edit track', onSelect: () => lib.startEditTrack(t) },
                ]} />
              {/if}
            </div>
            <div class="card-sub">{t.artists.map(a => a.name).join(', ') || '\u2014'}</div>
            <div class="card-foot">
              {#if t.duration != null}<span class="card-meta">{lib.fmtDuration(t.duration)}</span>{/if}
              <QualityBadge quality={t.quality} />
            </div>
          </div>
          {#if t.needs_validation}<span class="card-badge badge-warn" title="Needs review" aria-label="Needs review"><i class="pxi pxi-warning-diamond" aria-hidden="true"></i></span>{/if}
        </div>
      {/each}
    </div>
  {/if}
  {#if lib.tracksHasMore}
    <div class="status" use:infiniteScroll={() => lib.loadMoreTracks()}>
      {#if lib.tracksLoadingMore}
        <i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i> Loading more…
      {/if}
    </div>
  {/if}
  {#if lib.filteredTracks.length === 0}
    <div class="empty">
      <i class="pxi pxi-music" aria-hidden="true"></i>
      <p class="empty-title">{narrowed ? 'No tracks match.' : 'No tracks yet.'}</p>
    </div>
  {/if}
{/if}

<style>
  .status { display: flex; align-items: center; justify-content: center; gap: 8px; }
  .status .pxi { font-size: 16px; }

  .filter-btn { transition: background-color var(--motion-fast) var(--ease-out), border-color var(--motion-fast) var(--ease-out), color var(--motion-fast) var(--ease-out); }
  .tools { margin-left: auto; }

  .review-hint { margin: 0 0 12px; font-size: 13px; color: var(--warning); }
  .link-btn {
    min-height: 0;
    padding: 0;
    border: 0;
    background: none;
    color: var(--text-bright);
    font: inherit;
    font-weight: 500;
    text-decoration: underline;
    text-underline-offset: 2px;
    cursor: pointer;
  }

  /* The playing card: cyan marks what is happening now. */
  .card.playing .cover-wrap::after { box-shadow: inset 0 0 0 2px var(--live); }
  .card.playing .card-title { color: var(--live); }
  .card.unavailable .cover-wrap,
  .card.unavailable .card-body {
    opacity: 0.45;
    filter: grayscale(0.85);
  }
  .live-glyph { font-size: 16px; margin-right: 6px; vertical-align: -3px; }

  /* One fixed text height keeps rows of cards aligned, with or without a foot line. */
  .card-body { height: 4.5rem; }
  .card-foot { display: flex; align-items: center; gap: 8px; margin-top: 4px; }
  .card-foot .card-meta { margin-top: 0; font-size: 13px; }

  .card-badge { top: 8px; left: 8px; }
  .badge-warn .pxi { font-size: 16px; }
  .badge-warn { width: 24px; height: 24px; }

  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .tools { margin-left: 0; }
  }
</style>
