<script lang="ts">
  import LoadError from './LoadError.svelte';
  import { getContext } from 'svelte';
  import { lib, LIBRARY_PLAYER, type LibraryPlayer } from './store.svelte';
  import CardActions from './CardActions.svelte';
  import CardPlay from './CardPlay.svelte';
  import { platformLabel } from './platform';
  import { openFromCard } from './morph';
  import LibraryOptions from './LibraryOptions.svelte';
  import PixelCover from '../PixelCover.svelte';
  import {
    getPlaylistTracks,
    getSyncSchedules,
    createSyncSchedule,
    deleteSyncSchedule,
    type SyncScheduleDto,
  } from '../api';
  import { pop, roll } from '../motion';
  import { infiniteScroll } from '../utils/infiniteScroll';
  import type { LibraryTrackDto, PlaylistTrackDto } from '../types';

  const player = getContext<LibraryPlayer | undefined>(LIBRARY_PLAYER);
  let loadingPlayId: number | null = $state(null);

  // ── Scheduled sync (one-click subscribe by source_url) ──────────────────────
  let syncSchedules: SyncScheduleDto[] = $state([]);
  let syncSchedulesLoaded = $state(false);
  let syncToggling = $state(false);
  let syncError: string | null = $state(null);

  async function loadSyncSchedules() {
    try {
      syncSchedules = await getSyncSchedules();
    } catch (e: unknown) {
      syncError = e instanceof Error ? e.message : String(e);
    } finally {
      syncSchedulesLoaded = true;
    }
  }

  function findPlaylistSubscription(url: string): SyncScheduleDto | undefined {
    return syncSchedules.find((s) => s.entity_type === 'playlist' && s.url === url);
  }

  async function togglePlaylistSync(url: string, label: string) {
    syncError = null;
    syncToggling = true;
    try {
      const existing = findPlaylistSubscription(url);
      if (existing) {
        await deleteSyncSchedule(existing.id);
        syncSchedules = syncSchedules.filter((s) => s.id !== existing.id);
      } else {
        const created = await createSyncSchedule({ url, label });
        syncSchedules = [...syncSchedules, created];
      }
    } catch (e: unknown) {
      syncError = e instanceof Error ? e.message : String(e);
    } finally {
      syncToggling = false;
    }
  }

  $effect(() => {
    if (lib.drillPlaylistId != null && !syncSchedulesLoaded) {
      void loadSyncSchedules();
    }
  });

  function toLibraryTrack(t: PlaylistTrackDto): LibraryTrackDto {
    return {
      id: t.id,
      title: t.title,
      artists: t.artists,
      album: t.album,
      date: null,
      genre: t.genre,
      cover: t.cover,
      duration: t.duration,
      track_number: null,
      disc_number: null,
      label: null,
      file_path: t.file_path,
      quality: null,
      needs_validation: t.needs_validation,
      references: [],
      rating: null,
    };
  }

  let playableTracks = $derived(
    lib.drillPlaylistTracks.filter((t) => Boolean(t.file_path)).map(toLibraryTrack),
  );
  let activeDetailTrack = $derived(
    playableTracks.find((t) => player?.isCurrent(t.id)) ?? null,
  );
  let isDetailPlaying = $derived(
    activeDetailTrack != null && (player?.isPlaying(activeDetailTrack.id) ?? false),
  );

  function playDetailPlaylist() {
    if (!player || playableTracks.length === 0) return;
    if (activeDetailTrack) {
      player.play(activeDetailTrack, playableTracks);
    } else {
      player.play(playableTracks[0], playableTracks);
    }
  }

  async function playPlaylistFromCard(playlistId: number) {
    if (!player || loadingPlayId != null) return;
    loadingPlayId = playlistId;
    try {
      const tracks = await getPlaylistTracks(playlistId);
      const queue = tracks.filter((t) => Boolean(t.file_path)).map(toLibraryTrack);
      if (queue.length > 0) {
        player.play(queue[0], queue);
      }
    } finally {
      if (loadingPlayId === playlistId) loadingPlayId = null;
    }
  }

  function fmtDuration(secs: number | null): string {
    if (secs == null) return '—';
    const m = Math.floor(secs / 60);
    const s = secs % 60;
    return `${m}:${String(s).padStart(2, '0')}`;
  }

  function remoteCover(src: string | null | undefined): string | null {
    return src && /^https?:\/\//.test(src) ? src : null;
  }

  /** Total running time, e.g. 48:31 or 1:12:05. */
  function totalDuration(tracks: PlaylistTrackDto[]): string | null {
    const secs = tracks.reduce((sum, t) => sum + (t.duration ?? 0), 0);
    if (secs <= 0) return null;
    const h = Math.floor(secs / 3600);
    const m = Math.floor((secs % 3600) / 60);
    const s = String(Math.floor(secs % 60)).padStart(2, '0');
    return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${s}` : `${m}:${s}`;
  }

  function playlistMeta(source: string, owner: string | null): string {
    const n = lib.drillPlaylistTracks.length;
    return [platformLabel(source), owner, `${n} track${n !== 1 ? 's' : ''}`, totalDuration(lib.drillPlaylistTracks)].filter(Boolean).join(' · ');
  }

  // A count is shown only as the answer to a search or filter; the sidebar has the total.
  const narrowed = $derived(lib.playlistSearch.trim() !== '' || lib.playlistSource !== '' || lib.playlistOwner !== '');
</script>

<!-- ── PLAYLIST DETAIL ──────────────────────────────────────────────────────── -->
{#if lib.drillPlaylistId != null}
  {#if lib.drillPlaylistTracksLoading}
    <p class="status"><i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i> Loading tracks…</p>
  {:else if lib.drillPlaylistTracksError}
    <LoadError what="tracks" onRetry={() => lib.ensureTabLoaded()} />
  {:else}
    {@const playlist = lib.drillPlaylist}
    {#if playlist}
      <header class="detail-hero">
        <div class="cover-wrap detail-cover">
          <PixelCover src={remoteCover(playlist.cover)} seed="playlist:{playlist.id}" alt={playlist.name} loading="eager" />
        </div>
        <div class="detail-info">
          <h1>{playlist.name}</h1>
          <p class="detail-meta">{playlistMeta(playlist.source, playlist.owner)}</p>
          <div class="detail-actions">
            {#if player}
              <button
                class="btn-primary"
                onclick={playDetailPlaylist}
                disabled={playableTracks.length === 0}
                title={playableTracks.length === 0 ? 'No downloaded tracks in this playlist' : undefined}
              >
                <i class="pxi {isDetailPlaying ? 'pxi-pause' : 'pxi-play'}" aria-hidden="true"></i>
                {isDetailPlaying ? 'Pause' : 'Play'}
              </button>
            {/if}
            {#if playlist.source_url}
              {@const subscribed = !!findPlaylistSubscription(playlist.source_url)}
              <a class="btn-header" href={playlist.source_url} target="_blank" rel="noopener noreferrer">
                Open on {platformLabel(playlist.source)} <i class="pxi pxi-external-link" aria-hidden="true"></i>
              </a>
              <button
                class="btn-header btn-sync"
                class:active={subscribed}
                aria-pressed={subscribed}
                disabled={syncToggling}
                onclick={() => togglePlaylistSync(playlist.source_url!, playlist.name)}
              >
                {subscribed ? 'Stop syncing' : 'Sync automatically'}
              </button>
            {/if}
            <CardActions title={playlist.name} actions={[
              { label: 'Delete playlist', danger: true, onSelect: () => lib.handleDeletePlaylist(playlist.id) },
            ]} />
          </div>
          {#if syncError}
            <p class="sync-error">{syncError}</p>
          {/if}
        </div>
      </header>
    {:else}
      <p class="status">Loading playlist…</p>
    {/if}

    {#if lib.drillPlaylistTracks.length === 0}
      <div class="empty">
        <i class="pxi pxi-bulletlist" aria-hidden="true"></i>
        <p class="empty-title">No tracks in this playlist.</p>
      </div>
    {:else}
      <div class="table-wrap">
        <table>
          <thead>
            <tr><th>#</th><th>Title</th><th class="col-artists">Artists</th><th class="col-album">Album</th><th class="col-genre">Genre</th><th class="col-time">Duration</th></tr>
          </thead>
          <tbody>
            {#each lib.drillPlaylistTracks as t, i (t.id)}
              {@const playable = Boolean(player && t.file_path)}
              {@const current = player?.isCurrent(t.id) ?? false}
              {@const playing = player?.isPlaying(t.id) ?? false}
              <tr
                class:playable
                class:playing={current}
                class:unavailable={t.needs_validation || !t.file_path}
                title={t.needs_validation ? 'Needs review' : !t.file_path ? 'Audio unavailable' : undefined}
                onclick={() => { if (player && t.file_path) player.play(toLibraryTrack(t), playableTracks); }}
              >
                <td class="pl-idx">
                  <span class="idx-num">{i + 1}</span>
                  {#if playable}
                    <span class="idx-play" aria-hidden="true">
                      <i class="pxi {playing ? 'pxi-pause' : 'pxi-play'}" use:pop={playing}></i>
                    </span>
                  {/if}
                </td>
                <td class="pl-title">
                  {#if current}<i class="pxi pxi-volume-3 live-glyph" aria-hidden="true"></i>{/if}{t.title}{#if t.needs_validation}<span class="pl-warn-dot" title="Needs review"></span>{/if}
                  <span class="pl-artist-m">{t.artists.map(a => a.name).join(', ') || '—'}</span>
                </td>
                <td class="muted col-artists">{t.artists.map(a => a.name).join(', ') || '—'}</td>
                <td class="muted col-album">{t.album?.title ?? '—'}</td>
                <td class="muted col-genre">{t.genre ?? '—'}</td>
                <td class="muted col-time">{fmtDuration(t.duration)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  {/if}

<!-- ── PLAYLISTS GRID ─────────────────────────────────────────────────────── -->
{:else if lib.playlistsLoading}
  <p class="status"><i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i> Loading…</p>
{:else if lib.playlistsError}
  <LoadError what="playlists" onRetry={lib.handleRefresh} />
{:else}
  <LibraryOptions>
    {#snippet search()}
      <i class="pxi pxi-search" aria-hidden="true"></i>
      <input type="search" class="search" aria-label="Search playlists" placeholder="Search playlists" bind:value={lib.playlistSearch} />
    {/snippet}
    {#snippet children()}
      <div class="opt-row filter-controls">
        <span class="filter-field">
          <select
            class="filter-select"
            class:active={lib.playlistSource !== ''}
            aria-label="Filter by source"
            title="Filter by source"
            bind:value={lib.playlistSource}
          >
            <option value="">All sources</option>
            {#each lib.playlistSources as src (src)}
              <option value={src}>{platformLabel(src)}</option>
            {/each}
          </select>
          <i class="pxi pxi-chevron-down trail" aria-hidden="true"></i>
        </span>
        <span class="filter-field">
          <select
            class="filter-select"
            class:active={lib.playlistOwner !== ''}
            aria-label="Filter by author"
            title="Filter by author"
            bind:value={lib.playlistOwner}
          >
            <option value="">All authors</option>
            {#each lib.playlistOwners as owner (owner)}
              <option value={owner}>{owner}</option>
            {/each}
            {#if lib.playlistHasUnknownOwner}
              <option value="__none__">Unknown</option>
            {/if}
          </select>
          <i class="pxi pxi-chevron-down trail" aria-hidden="true"></i>
        </span>
      </div>
      {#if narrowed}<span class="count" use:roll={lib.filteredPlaylists.length}>{lib.filteredPlaylists.length} playlist{lib.filteredPlaylists.length !== 1 ? 's' : ''}</span>{/if}
    {/snippet}
  </LibraryOptions>

  {#if lib.filteredPlaylists.length === 0}
    <div class="empty">
      <i class="pxi pxi-bulletlist" aria-hidden="true"></i>
      <p class="empty-title">No playlists found.</p>
    </div>
  {:else}
    <div class="card-grid">
      {#each lib.filteredPlaylists as p (p.id)}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
        <div class="card clickable" role="button" tabindex="0" aria-label={`Open ${p.name}`}
          onclick={(e) => openFromCard(e, () => lib.drillIntoPlaylist(p))}
          onkeydown={(e) => { if (e.target === e.currentTarget && e.key === 'Enter') openFromCard(e, () => lib.drillIntoPlaylist(p)); }}>
          <div class="cover-wrap">
            <PixelCover src={remoteCover(p.cover)} seed="playlist:{p.id}" alt="" />
          </div>
          {#if player}
            <CardPlay label="Play {p.name}" loading={loadingPlayId === p.id} onclick={() => void playPlaylistFromCard(p.id)} />
          {/if}
          <div class="card-body">
            <div class="card-head">
              <div class="card-title" title={p.name}>{p.name}</div>
              <CardActions title={p.name} actions={[
                { label: 'Delete playlist', danger: true, onSelect: () => lib.handleDeletePlaylist(p.id) },
              ]} />
            </div>
            <div class="card-sub">{platformLabel(p.source)}{#if p.owner} · {p.owner}{/if}</div>
          </div>
        </div>
      {/each}
    </div>
    {#if lib.playlistsHasMore}
      <div class="status" use:infiniteScroll={() => lib.loadMorePlaylists()}>
        {#if lib.playlistsLoadingMore}
          <i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i> Loading more…
        {/if}
      </div>
    {/if}
  {/if}
{/if}

<style>
  .card-body { height: 3.75rem; }

  .filter-field {
    position: relative;
    display: inline-flex;
    align-items: center;
    min-width: 0;
  }
  .filter-field .trail {
    position: absolute;
    right: 8px;
    top: 50%;
    translate: 0 -50%;
    font-size: 16px;
    color: var(--muted-2);
    pointer-events: none;
  }
  .filter-select {
    width: auto;
    max-width: 180px;
    min-height: 36px;
    padding: 0 28px 0 12px;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--text);
    font-family: inherit;
    font-size: 13px;
    font-weight: 500;
    cursor: pointer;
    appearance: none;
    -webkit-appearance: none;
    text-overflow: ellipsis;
    transition: background-color var(--motion-fast) var(--ease-out), border-color var(--motion-fast) var(--ease-out), color var(--motion-fast) var(--ease-out);
  }
  .filter-select:hover { background: var(--surface-2); border-color: var(--border-heavy); }
  .filter-select.active {
    color: var(--accent);
    border-color: color-mix(in srgb, var(--accent) 45%, transparent);
    background: var(--accent-muted);
  }
  .filter-select option { background: var(--float); color: var(--text); }

  .detail-actions a { text-decoration: none; }
  .btn-sync.active {
    color: var(--accent);
    border-color: color-mix(in srgb, var(--accent) 45%, transparent);
    background: var(--accent-muted);
  }
  .sync-error { margin: 8px 0 0; font-size: 13px; color: var(--error); }

  .pl-title { font-weight: 500; color: var(--text-bright); }
  tr.playable { cursor: pointer; }
  tr.unavailable td { opacity: 0.45; }
  tr.unavailable .pl-title { color: var(--muted); }
  tr.playing td { background: color-mix(in srgb, var(--live) 9%, transparent); opacity: 1; }
  tr.playing .pl-title { color: var(--live); }
  .pl-warn-dot {
    display: inline-block;
    width: 6px;
    height: 6px;
    margin-left: 8px;
    border-radius: 50%;
    background: var(--warning);
    vertical-align: middle;
  }
  .live-glyph { font-size: 16px; margin-right: 6px; vertical-align: -3px; }

  .pl-idx { position: relative; width: 44px; color: var(--muted-2); font-variant-numeric: tabular-nums; }
  .pl-artist-m { display: none; }
  .col-time { text-align: right; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .idx-play { display: none; font-size: 16px; color: var(--text-bright); }
  tr.playable:hover .idx-num,
  tr.playing .idx-num { display: none; }
  tr.playable:hover .idx-play,
  tr.playing .idx-play { display: inline-flex; align-items: center; }
  tr.playing .idx-play { color: var(--live); }

  .status { display: flex; align-items: center; justify-content: center; gap: 8px; }
  .status .pxi { font-size: 16px; }

  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .filter-field { flex: 1 1 0; }
    .filter-select { width: 100%; max-width: none; min-width: 0; min-height: 44px; font-size: 16px; }
    .col-album, .col-genre, .col-artists { display: none; }
    .pl-artist-m { display: block; margin-top: 2px; font-size: 13px; font-weight: 400; color: var(--muted); }
  }
</style>
