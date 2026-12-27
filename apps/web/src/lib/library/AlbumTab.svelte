<script lang="ts">
  import LoadError from './LoadError.svelte';
  import { lib } from './store.svelte';
  import TrackTable from './TrackTable.svelte';
  import SortDropdown from './SortDropdown.svelte';
  import AlbumGrid from './AlbumGrid.svelte';
  import LibraryOptions from './LibraryOptions.svelte';
  import CoverGlow from '../CoverGlow.svelte';
  import PixelCover from '../PixelCover.svelte';
  import { runNavigation } from '../navigation-motion';
  import { scale } from 'svelte/transition';
  import { duration, roll } from '../motion';
  import CardActions from './CardActions.svelte';
  import MergeBar from './MergeBar.svelte';
  import ViewToggle from './ViewToggle.svelte';
  import { infiniteScroll } from '../utils/infiniteScroll';
  import type { LibraryAlbumDto, LibraryTrackDto } from '../types';

  const albumSortOptions = [
    { value: 'title', label: 'Title' },
    { value: 'date', label: 'Date' },
    { value: 'artist', label: 'Artist' },
    { value: 'track_count', label: 'Tracks' },
  ];

  function remoteCover(src: string | null | undefined): string | null {
    return src && /^https?:\/\//.test(src) ? src : null;
  }

  /** The album's own cover, or else one from its tracks. */
  const albumArt = $derived(
    remoteCover(lib.drillAlbum?.cover) ?? lib.albumTracks.find((t) => t.cover)?.cover ?? null,
  );

  /** Total running time, e.g. 48:31 or 1:12:05. */
  function totalDuration(tracks: LibraryTrackDto[]): string | null {
    const secs = tracks.reduce((sum, t) => sum + (t.duration ?? 0), 0);
    if (secs <= 0) return null;
    const h = Math.floor(secs / 3600);
    const m = Math.floor((secs % 3600) / 60);
    const s = String(Math.floor(secs % 60)).padStart(2, '0');
    return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${s}` : `${m}:${s}`;
  }

  function albumMeta(a: LibraryAlbumDto): string {
    const parts: (string | null | undefined)[] = [a.album_type === 'Unknown' ? null : a.album_type, a.date?.slice(0, 4)];
    if (!lib.drillAlbumLoading) {
      parts.push(`${lib.albumTracks.length} track${lib.albumTracks.length !== 1 ? 's' : ''}`);
      parts.push(totalDuration(lib.albumTracks));
    }
    return parts.filter(Boolean).join(' · ');
  }

  // A count is shown only as the answer to a search; the sidebar has the total.
  const narrowed = $derived(lib.albumSearch.trim() !== '');
</script>

<!-- ── ALBUM DETAIL ──────────────────────────────────────────────────────── -->
{#if lib.drillAlbum}
  {@const album = lib.drillAlbum}
  <header class="detail-hero glowing">
    <CoverGlow src={albumArt} />
    <div class="cover-wrap detail-cover">
      <PixelCover size="large" src={albumArt} seed="album:{album.id}" alt={album.title} loading="eager" />
    </div>
    <div class="detail-info">
      <h1>{album.title}</h1>
      {#if album.artists.length}<p class="detail-sub">{album.artists.map(a => a.name).join(', ')}</p>{/if}
      <p class="detail-meta">{albumMeta(album)}</p>
      <div class="detail-actions">
        <button class="btn-edit" onclick={() => lib.startEditAlbum(album)}>Edit</button>
        <CardActions title={album.title} actions={[{ label: 'Delete album', danger: true, onSelect: () => lib.handleDeleteAlbum(album.id) }]} />
      </div>
    </div>
  </header>
  <h2 class="section-title">
    Tracks
    {#if lib.drillAlbumLoading}<i class="pxi pxi-loader pxi-spin section-count" role="img" aria-label="Loading tracks"></i>{/if}
  </h2>
  <TrackTable tracks={lib.albumTracks} showAlbumCol={false} />
  {#if !lib.drillAlbumLoading && lib.albumTracks.length === 0}<p class="status">No tracks in this album.</p>{/if}

<!-- ── LOADING / ERROR ────────────────────────────────────────────────────── -->
{:else if (lib.drillAlbumId != null && lib.drillAlbumLoading) || lib.albumsLoading}
  <p class="status"><i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i> Loading…</p>
{:else if lib.albumsError}
  <LoadError what="albums" onRetry={lib.handleRefresh} />

<!-- ── ALBUMS LIST / GRID ────────────────────────────────────────────────── -->
{:else}
  <LibraryOptions>
    {#snippet search()}
      <i class="pxi pxi-search" aria-hidden="true"></i>
      <input type="search" class="search" aria-label="Search albums or artists" placeholder="Search albums or artists" bind:value={lib.albumSearch} />
    {/snippet}
    {#snippet children()}
      <div class="opt-row">
        <button
          class="filter-btn"
          class:active={lib.albumSimilarFilterActive}
          aria-pressed={lib.albumSimilarFilterActive}
          onclick={() => { lib.albumSimilarFilterActive = !lib.albumSimilarFilterActive; }}
          title="Dim albums that have no similar title, so likely duplicates stand out"
        >
          Possible duplicates
        </button>
      </div>
      <div class="opt-row tools">
        <SortDropdown
          value={lib.albumsSortBy}
          direction={lib.albumsSortDir}
          options={albumSortOptions}
          onChange={(val) => lib.albumsSortBy = val as any}
          onDirectionChange={(dir) => lib.albumsSortDir = dir}
        />
        <ViewToggle value={lib.albumsView} onChange={(v) => (lib.albumsView = v)} />
      </div>
      {#if narrowed}<span class="count" use:roll={lib.albumsTotal}>{lib.albumsTotal} album{lib.albumsTotal !== 1 ? 's' : ''}</span>{/if}
    {/snippet}
  </LibraryOptions>

  {#if lib.albumsView === 'list'}
    <div class="table-wrap">
      <table>
        <thead><tr><th>Title</th><th class="col-more">Artists</th><th class="col-more">Type</th><th class="col-more">Date</th><th class="col-actions" aria-label="Actions"></th></tr></thead>
        <tbody>
          {#each lib.filteredAlbums as a (a.id)}
            {@const sel = lib.selectedAlbumIds.has(a.id)}
            {@const dimmed = lib.albumSimilarFilterActive && !lib.similarAlbumIds.has(a.id)}
            {@const pickable = lib.albumMergePicking && sel}
            <tr
              class:row-selected={sel}
              class:row-dimmed={dimmed}
              class:row-pickable={pickable}
              class:row-faded={lib.albumMergePicking && !sel}
              onmouseenter={() => (lib.hoveredItem = { type: 'album', id: a.id })}
              onmouseleave={() => (lib.hoveredItem = null)}
              onclick={(e) => {
                if (lib.albumMergePicking) { if (sel) lib.pickAlbumMergeTarget(a.id); }
                else if (e.shiftKey) { e.preventDefault(); lib.toggleAlbumSelection(a.id); }
              }}
            >
              <td>
                <span class="row-title">
                  <span class="title-link" class:muted={dimmed} onclick={(e) => { if (!lib.albumMergePicking && !e.shiftKey) runNavigation(() => lib.drillIntoAlbum(a)); }} role="button" tabindex="0"
                    onkeydown={(e) => e.key === 'Enter' && runNavigation(() => lib.drillIntoAlbum(a))}>{a.title}</span>
                  {#if sel}<span class="badge-sel" aria-label="Selected" transition:scale={{ start: 0.5, duration: duration(160) }}><i class="pxi pxi-check" aria-hidden="true"></i></span>{/if}
                </span>
                <span class="row-artist-m">{a.artists.map(x => x.name).join(', ') || '\u2014'}</span>
              </td>
              <td class="muted col-more">{a.artists.map(x => x.name).join(', ') || '\u2014'}</td>
              <td class="muted col-more">{a.album_type === 'Unknown' ? '\u2014' : a.album_type}</td>
              <td class="muted col-more">{a.date ?? '\u2014'}</td>
              <td class="row-actions">
                {#if !lib.albumMergePicking}
                  <button class="btn-ghost btn-sm btn-select" class:chosen={sel} aria-pressed={sel} onclick={(e) => { e.stopPropagation(); lib.toggleAlbumSelection(a.id); }}>{sel ? 'Selected' : 'Select'}</button>
                  <button class="btn-rate row-icon" title="Edit (E)" aria-label={`Edit ${a.title}`} onclick={(e) => { e.stopPropagation(); lib.startEditAlbum(a); }}><i class="pxi pxi-pencil" aria-hidden="true"></i></button>
                  <button class="btn-rate row-icon row-delete" title="Delete" aria-label={`Delete ${a.title}`} onclick={(e) => { e.stopPropagation(); lib.handleDeleteAlbum(a.id); }}><i class="pxi pxi-trash" aria-hidden="true"></i></button>
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {:else}
    <AlbumGrid />
  {/if}
  {#if lib.albumsHasMore}
    <div class="status" use:infiniteScroll={() => lib.loadMoreAlbums()}>
      {#if lib.albumsLoadingMore}
        <i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i> Loading more…
      {/if}
    </div>
  {/if}
  {#if lib.filteredAlbums.length === 0}
    <div class="empty">
      <i class="pxi pxi-album" aria-hidden="true"></i>
      <p class="empty-title">No albums found.</p>
    </div>
  {/if}

  {#if lib.selectedAlbumIds.size >= 2}
    <MergeBar
      noun="album"
      count={lib.selectedAlbumIds.size}
      picking={lib.albumMergePicking}
      saving={lib.albumMergeSaving}
      onStart={lib.startAlbumMergePicking}
      onCancelPicking={lib.cancelAlbumMergePicking}
      onClear={lib.clearAlbumSelection}
    />
  {/if}
{/if}

<style>
  /* The light falls from the cover across the header and onto the first tracks. */
  .glowing { --glow-inset: -170px auto -150px -90px; --glow-width: min(600px, 100% + 180px); position: relative; margin-top: 12px; isolation: isolate; }
  .section-title { display: flex; align-items: baseline; gap: 8px; font-size: 16px; }
  i.section-count { font-size: 16px; align-self: center; color: var(--muted-2); }

  .status { display: flex; align-items: center; justify-content: center; gap: 8px; }
  .status .pxi { font-size: 16px; }
  .tools { margin-left: auto; }

  /* Row selection */
  .row-title { display: inline-flex; align-items: center; gap: 8px; }
  .muted { color: var(--muted); }
  tr { transition: opacity var(--motion-fast) var(--ease-out); }
  tr.row-selected td { background: var(--accent-muted); }
  tr.row-dimmed { opacity: 0.2; }
  tr.row-faded { opacity: 0.3; pointer-events: none; }
  tr.row-pickable { cursor: pointer; }
  tr.row-pickable:hover td { background: color-mix(in srgb, var(--success) 14%, transparent); }
  .badge-sel {
    display: inline-grid; place-items: center;
    width: 18px; height: 18px; border-radius: 4px;
    background: var(--accent); color: var(--on-accent); font-size: 16px;
  }
  tr.row-pickable .badge-sel { background: var(--success); color: var(--on-success); }

  /* Row actions wait quietly: the selection stays visible, edit and delete come with the row. */
  .row-artist-m { display: none; }
  .col-actions { width: 180px; }
  .row-actions { white-space: nowrap; text-align: right; }
  .row-actions .btn-select { color: var(--muted); border-color: transparent; }
  .row-actions .btn-select.chosen { color: var(--accent); }
  .row-icon { width: 32px; height: 32px; padding: 0; }
  .row-delete:hover { color: var(--error); }
  @media (hover: hover) and (pointer: fine) {
    .row-actions .btn-select:not(.chosen), .row-icon { opacity: 0; }
    tr:hover .row-actions .btn-select, tr:hover .row-icon,
    tr:focus-within .row-actions .btn-select, tr:focus-within .row-icon { opacity: 1; }
  }

  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .col-actions { width: auto; }
    .col-more { display: none; }
    .row-artist-m { display: block; margin-top: 2px; font-size: 13px; color: var(--muted); }
  }
</style>
