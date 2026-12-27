<script lang="ts">
  import LoadError from './LoadError.svelte';
  import { lib } from './store.svelte';
  import TrackTable from './TrackTable.svelte';
  import SortDropdown from './SortDropdown.svelte';
  import ArtistSyncSources from './ArtistSyncSources.svelte';
  import VirtualCardGrid from './VirtualCardGrid.svelte';
  import CardActions from './CardActions.svelte';
  import LibraryOptions from './LibraryOptions.svelte';
  import PixelCover from '../PixelCover.svelte';
  import { runNavigation } from '../navigation-motion';
  import { scale } from 'svelte/transition';
  import { duration, roll } from '../motion';
  import { openFromCard } from './morph';
  import MergeBar from './MergeBar.svelte';
  import ViewToggle from './ViewToggle.svelte';
  import { infiniteScroll } from '../utils/infiniteScroll';
  import type { LibraryAlbumDto, LibraryTrackDto } from '../types';

  function clearHoveredArtist() {
    if (lib.hoveredItem?.type === 'artist') lib.hoveredItem = null;
  }

  const artistSortOptions = [
    { value: 'name', label: 'Name' },
    { value: 'track_count', label: 'Tracks' },
    { value: 'album_count', label: 'Albums' },
  ];

  function remoteCover(src: string | null | undefined): string | null {
    return src && /^https?:\/\//.test(src) ? src : null;
  }

  /** Total running time, e.g. 48:31 or 1:12:05. */
  function totalDuration(tracks: LibraryTrackDto[]): string | null {
    const secs = tracks.reduce((sum, t) => sum + (t.duration ?? 0), 0);
    if (secs <= 0) return null;
    const h = Math.floor(secs / 3600);
    const m = Math.floor((secs % 3600) / 60);
    const s = String(Math.floor(secs % 60)).padStart(2, '0');
    return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${s}` : `${m}:${s}`;
  }

  function plural(n: number, word: string): string {
    return `${n} ${word}${n !== 1 ? 's' : ''}`;
  }

  function albumMeta(a: LibraryAlbumDto): string {
    const parts: (string | null | undefined)[] = [a.album_type === 'Unknown' ? null : a.album_type, a.date?.slice(0, 4)];
    if (!lib.drillAlbumLoading) parts.push(plural(lib.albumTracks.length, 'track'), totalDuration(lib.albumTracks));
    return parts.filter(Boolean).join(' · ');
  }

  function artistMeta(): string {
    const parts: (string | null)[] = [];
    if (!lib.drillArtistLoading) {
      parts.push(plural(lib.artistAlbums.length, 'album'));
      parts.push(plural(lib.artistTracks.length, 'track'), totalDuration(lib.artistTracks));
    }
    return parts.filter(Boolean).join(' · ');
  }

  // A count is shown only as the answer to a search; the sidebar has the total.
  const narrowed = $derived(lib.artistSearch.trim() !== '');
</script>

<!-- ── ALBUM DETAIL (within artist context) ──────────────────────────────── -->
{#if lib.drillArtist && lib.drillAlbum}
  {@const album = lib.drillAlbum}
  <header class="detail-hero">
    <div class="cover-wrap detail-cover">
      <PixelCover size="large" src={remoteCover(album.cover)} seed="album:{album.id}" alt={album.title} loading="eager" />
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

<!-- ── ARTIST DETAIL ─────────────────────────────────────────────────────── -->
{:else if lib.drillArtist}
  {@const artist = lib.drillArtist}
  <header class="detail-hero">
    <div class="cover-wrap artist-avatar detail-cover">
      <PixelCover size="large" src={remoteCover(artist.icon)} seed="artist:{artist.id}" alt={artist.name} loading="eager" />
    </div>
    <div class="detail-info">
      <h1>{artist.name}</h1>
      <p class="detail-meta">{artistMeta()}</p>
      <div class="detail-actions">
        <button class="btn-edit" onclick={() => lib.startEditArtist(artist)}>Edit</button>
        <CardActions title={artist.name} actions={[{ label: 'Delete artist', danger: true, onSelect: () => lib.handleDeleteArtist(artist.id) }]} />
      </div>
      <ArtistSyncSources
        artistId={artist.id}
        artistName={artist.name}
        references={artist.references}
      />
    </div>
  </header>

  <!-- Albums compact grid -->
  {#if lib.drillArtistLoading && lib.artistAlbums.length === 0}
    <p class="status"><i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i> Loading albums…</p>
  {:else if lib.artistAlbums.length > 0}
    <h2 class="section-title">Albums</h2>
    <div class="card-grid compact artist-albums">
      {#each lib.artistAlbums as a (a.id)}
        <div class="card clickable"
          onmouseenter={() => (lib.hoveredItem = { type: 'album', id: a.id })}
          onmouseleave={() => (lib.hoveredItem = null)}
          onclick={(e) => openFromCard(e, () => lib.drillIntoAlbum(a))} role="button" tabindex="0"
          onkeydown={(e) => { if (e.target === e.currentTarget && e.key === 'Enter') openFromCard(e, () => lib.drillIntoAlbum(a)); }}>
          <div class="cover-wrap">
            <PixelCover size="large" src={remoteCover(a.cover)} seed="album:{a.id}" alt={a.title} />
          </div>
          <div class="card-body">
            <div class="card-head">
              <div class="card-title" title={a.title}>{a.title}</div>
              <CardActions title={a.title} actions={[
                { label: 'Edit album', onSelect: () => lib.startEditAlbum(a) },
                { label: 'Delete album', danger: true, onSelect: () => lib.handleDeleteAlbum(a.id) },
              ]} />
            </div>
            {#if a.date}<div class="card-meta">{a.date.slice(0, 4)}</div>{/if}
          </div>
        </div>
      {/each}
    </div>
  {/if}

  <!-- Tracks grouped by album -->
  {#if lib.drillArtistLoading && lib.artistTracks.length === 0}
    <p class="status"><i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i> Loading tracks…</p>
  {:else if lib.artistTracksByAlbum.length > 0}
    <h2 class="section-title tracks-title">Tracks</h2>
    {#each lib.artistTracksByAlbum as group (group.albumId ?? '__none__')}
      <section class="album-section">
        <div class="album-section-header">
          {#if group.albumId != null}
            <div class="cover-wrap album-section-thumb">
              <PixelCover src={remoteCover(group.albumCover)} seed="album:{group.albumId}" alt="" />
            </div>
            {@const fullAlbum = lib.artistAlbums.find(x => x.id === group.albumId)}
            {#if fullAlbum}
              <span class="album-section-name title-link"
                onclick={() => runNavigation(() => lib.drillIntoAlbum(fullAlbum))}
                role="button" tabindex="0"
                onkeydown={(e) => e.key === 'Enter' && runNavigation(() => lib.drillIntoAlbum(fullAlbum))}>
                {group.albumTitle}
              </span>
            {:else}
              <span class="album-section-name">{group.albumTitle}</span>
            {/if}
          {:else}
            <span class="album-section-name muted">No album</span>
          {/if}
          <span class="section-count album-section-count">{plural(group.tracks.length, 'track')}</span>
        </div>
        <TrackTable tracks={group.tracks} showAlbumCol={false} />
      </section>
    {/each}
  {:else if !lib.drillArtistLoading && lib.artistAlbums.length === 0}
    <div class="empty">
      <i class="pxi pxi-user" aria-hidden="true"></i>
      <p class="empty-title">No content found for this artist.</p>
    </div>
  {/if}

<!-- ── LOADING / ERROR ────────────────────────────────────────────────────── -->
{:else if (lib.drillArtistId != null && lib.drillArtistLoading) || lib.artistsLoading}
  <p class="status"><i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i> Loading…</p>
{:else if lib.artistsError}
  <LoadError what="artists" onRetry={lib.handleRefresh} />

<!-- ── ARTISTS LIST / GRID ───────────────────────────────────────────────── -->
{:else}
  <LibraryOptions>
    {#snippet search()}
      <i class="pxi pxi-search" aria-hidden="true"></i>
      <input type="search" class="search" aria-label="Search artists" placeholder="Search artists" bind:value={lib.artistSearch} />
    {/snippet}
    {#snippet children()}
      <div class="opt-row">
        <button
          class="filter-btn"
          class:active={lib.similarFilterActive}
          aria-pressed={lib.similarFilterActive}
          onclick={() => { lib.similarFilterActive = !lib.similarFilterActive; }}
          title="Dim artists that have no similar name, so likely duplicates stand out"
        >
          Possible duplicates
        </button>
      </div>
      <div class="opt-row tools">
        <SortDropdown
          value={lib.artistsSortBy}
          direction={lib.artistsSortDir}
          options={artistSortOptions}
          onChange={(val) => lib.artistsSortBy = val as any}
          onDirectionChange={(dir) => lib.artistsSortDir = dir}
        />
        <ViewToggle value={lib.artistsView} onChange={(v) => (lib.artistsView = v)} />
      </div>
      {#if narrowed}<span class="count" use:roll={lib.artistsTotal}>{lib.artistsTotal} artist{lib.artistsTotal !== 1 ? 's' : ''}</span>{/if}
    {/snippet}
  </LibraryOptions>

  {#if lib.artistsView === 'list'}
    <div class="table-wrap">
      <table>
        <thead><tr><th>Name</th><th class="col-actions" aria-label="Actions"></th></tr></thead>
        <tbody>
          {#each lib.filteredArtists as a (a.id)}
            {@const sel = lib.selectedArtistIds.has(a.id)}
            {@const dimmed = lib.similarFilterActive && !lib.similarArtistIds.has(a.id)}
            {@const pickable = lib.mergePicking && sel}
            <tr
              class:row-selected={sel}
              class:row-dimmed={dimmed}
              class:row-pickable={pickable}
              class:row-faded={lib.mergePicking && !sel}
              onmouseenter={() => (lib.hoveredItem = { type: 'artist', id: a.id })}
              onmouseleave={() => (lib.hoveredItem = null)}
              onclick={(e) => {
                if (lib.mergePicking) { if (sel) lib.pickMergeTarget(a.id); }
                else if (e.shiftKey) { e.preventDefault(); lib.toggleArtistSelection(a.id); }
                else { runNavigation(() => lib.drillIntoArtist(a)); }
              }}
            >
              <td>
                <span class="row-title">
                  <span class="artist-name" class:muted={dimmed} role="button" tabindex="0"
                    onkeydown={(e) => { if (e.key === 'Enter' && !lib.mergePicking) runNavigation(() => lib.drillIntoArtist(a)); }}>{a.name}</span>
                  {#if sel}<span class="badge-sel" aria-label="Selected" transition:scale={{ start: 0.5, duration: duration(160) }}><i class="pxi pxi-check" aria-hidden="true"></i></span>{/if}
                </span>
              </td>
              <td class="row-actions">
                {#if !lib.mergePicking}
                  <button class="btn-ghost btn-sm btn-select" class:chosen={sel} aria-pressed={sel} onclick={(e) => { e.stopPropagation(); lib.toggleArtistSelection(a.id); }}>{sel ? 'Selected' : 'Select'}</button>
                  <button class="btn-rate row-icon" title="Edit (E)" aria-label={`Edit ${a.name}`} onclick={(e) => { e.stopPropagation(); lib.startEditArtist(a); }}><i class="pxi pxi-pencil" aria-hidden="true"></i></button>
                  <button class="btn-rate row-icon row-delete" title="Delete" aria-label={`Delete ${a.name}`} onclick={(e) => { e.stopPropagation(); lib.handleDeleteArtist(a.id); }}><i class="pxi pxi-trash" aria-hidden="true"></i></button>
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {:else}
    <VirtualCardGrid items={lib.filteredArtists} onWindowChange={clearHoveredArtist}>
      {#snippet card(a)}
        {@const sel = lib.selectedArtistIds.has(a.id)}
        {@const dimmed = lib.similarFilterActive && !lib.similarArtistIds.has(a.id)}
        {@const pickable = lib.mergePicking && sel}
        <div class="card artist-card"
          class:clickable={!lib.mergePicking}
          class:card-selected={sel}
          class:card-dimmed={dimmed}
          class:card-pickable={pickable}
          class:card-faded={lib.mergePicking && !sel}
          onmouseenter={() => (lib.hoveredItem = { type: 'artist', id: a.id })}
          onmouseleave={() => (lib.hoveredItem = null)}
          onclick={(e) => {
            if (lib.mergePicking) { if (sel) lib.pickMergeTarget(a.id); }
            else if (e.shiftKey) { e.preventDefault(); lib.toggleArtistSelection(a.id); }
            else { openFromCard(e, () => lib.drillIntoArtist(a)); }
          }}
          role="button" tabindex="0"
          onkeydown={(e) => {
            if (e.target !== e.currentTarget) return;
            if (e.key === 'Enter') {
              if (lib.mergePicking && sel) lib.pickMergeTarget(a.id);
              else if (!lib.mergePicking) openFromCard(e, () => lib.drillIntoArtist(a));
            } else if (e.key === ' ') { e.preventDefault(); lib.toggleArtistSelection(a.id); }
          }}
        >
          <div class="cover-wrap artist-avatar">
            <PixelCover size="large" src={remoteCover(a.icon)} seed="artist:{a.id}" alt={a.name} />
          </div>
          <div class="card-body artist-card-body">
            <div class="card-head">
              <div class="card-title" title={a.name}>{a.name}</div>
              {#if !lib.mergePicking}
                <CardActions title={a.name} actions={[
                  { label: sel ? 'Selected' : 'Select', pressed: sel, onSelect: () => lib.toggleArtistSelection(a.id) },
                  { label: 'Edit artist', onSelect: () => lib.startEditArtist(a) },
                  { label: 'Delete artist', danger: true, onSelect: () => lib.handleDeleteArtist(a.id) },
                ]} />
              {/if}
            </div>
          </div>
          {#if sel}<span class="card-sel-badge" aria-label="Selected" transition:scale={{ start: 0.5, duration: duration(160) }}><i class="pxi pxi-check" aria-hidden="true"></i></span>{/if}
        </div>
      {/snippet}
    </VirtualCardGrid>
  {/if}
  {#if lib.artistsHasMore}
    <div class="status" use:infiniteScroll={() => lib.loadMoreArtists()}>
      {#if lib.artistsLoadingMore}
        <i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i> Loading more…
      {/if}
    </div>
  {/if}
  {#if lib.filteredArtists.length === 0}
    <div class="empty">
      <i class="pxi pxi-users" aria-hidden="true"></i>
      <p class="empty-title">No artists found.</p>
    </div>
  {/if}

  {#if lib.selectedArtistIds.size >= 2}
    <MergeBar
      noun="artist"
      count={lib.selectedArtistIds.size}
      picking={lib.mergePicking}
      saving={lib.mergeSaving}
      onStart={lib.startMergePicking}
      onCancelPicking={lib.cancelMergePicking}
      onClear={lib.clearArtistSelection}
    />
  {/if}
{/if}

<style>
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
  .artist-name { color: var(--text-bright); font-weight: 500; cursor: pointer; }
  .artist-name:hover { color: var(--accent); }

  /* Row actions wait quietly: the selection stays visible, edit and delete come with the row. */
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

  /* Artist detail: albums strip and per-album track sections with hairline headers. */
  .artist-albums { margin-bottom: 40px; }
  .artist-albums .card-body { height: 3.25rem; }
  @media (max-width: 480px) {
    .artist-albums { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  }
  .tracks-title { margin-bottom: 16px; padding-bottom: 0; border-bottom: 0; }
  .album-section { margin-bottom: 32px; }
  .album-section-header {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 8px;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--border);
  }
  .album-section-thumb { width: 32px; height: 32px; flex: 0 0 auto; border-radius: var(--radius-chip); }
  .album-section-name { min-width: 0; font-size: 14px; font-weight: 600; letter-spacing: -0.01em; color: var(--text-bright); overflow-wrap: anywhere; }
  .album-section-name.muted { color: var(--muted); font-weight: 500; }
  .album-section-count { margin-left: auto; white-space: nowrap; font-size: 13px; color: var(--muted-2); font-variant-numeric: tabular-nums; }

  /* Artist grid: same card grammar as AlbumGrid, circular avatars. */
  .artist-card-body { height: 3.25rem; box-sizing: border-box; text-align: center; }
  .card { transition: opacity var(--motion-fast) var(--ease-out); }
  .card-selected :global(.cover-wrap)::after { box-shadow: inset 0 0 0 2px var(--accent); }
  .card-dimmed { opacity: 0.2; }
  .card-faded { opacity: 0.3; pointer-events: none; }
  .card-pickable { cursor: pointer; }
  .card-pickable:hover :global(.cover-wrap)::after { box-shadow: inset 0 0 0 2px var(--success); }
  .card-sel-badge {
    position: absolute; top: 8px; left: 8px; z-index: 2;
    display: grid; place-items: center;
    width: 24px; height: 24px; border-radius: 4px;
    background: var(--accent); color: var(--on-accent); font-size: 16px;
  }
  .card-pickable .card-sel-badge { background: var(--success); color: var(--on-success); }

  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .album-section-header { flex-wrap: wrap; }
    .col-actions { width: auto; }
  }
</style>
