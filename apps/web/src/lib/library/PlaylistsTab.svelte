<script lang="ts">
  import LoadError from './LoadError.svelte';
  import { getContext } from 'svelte';
  import { lib, LIBRARY_PLAYER, type LibraryPlayer } from './store.svelte';
  import CardActions from './CardActions.svelte';
  import { platformLabel } from './platform';
  import PixelCover from '../PixelCover.svelte';
  import PlaylistChoices from './PlaylistChoices.svelte';
  import PlaylistSync from './PlaylistSync.svelte';
  import { pop } from '../motion';
  import type { LibraryTrackDto, PlaylistTrackDto } from '../types';

  /** Opens Review, where this playlist's unavailable tracks wait. */
  let { onNavigateReview }: { onNavigateReview?: () => void } = $props();

  const player = getContext<LibraryPlayer | undefined>(LIBRARY_PLAYER);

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
  let inReview = $derived(lib.drillPlaylistTracks.filter((t) => t.needs_validation).length);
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

</script>

<!-- ── PLAYLIST DETAIL ──────────────────────────────────────────────────────── -->
{#if lib.drillPlaylistId != null}
  {#if lib.drillPlaylistTracksLoading}
    <p class="status"><i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i> Loading tracks…</p>
  {:else if lib.drillPlaylistTracksError}
    <LoadError what="tracks" onRetry={() => lib.drillPlaylistId != null && lib.loadDrillPlaylistTracks(lib.drillPlaylistId)} />
  {:else}
    {@const playlist = lib.drillPlaylist}
    {#if playlist}
      <header class="detail-hero">
        <div class="cover-wrap detail-cover">
          <PixelCover size="large" src={remoteCover(playlist.cover)} seed="playlist:{playlist.id}" alt={playlist.name} loading="eager" />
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
            <CardActions title={playlist.name} actions={[
              { label: 'Delete playlist', danger: true, onSelect: () => lib.handleDeletePlaylist(playlist.id) },
            ]} />
          </div>
        </div>
      </header>
      {#if playlist.source_url}
        {#key playlist.id}
          <PlaylistSync
            playlistId={playlist.id}
            name={playlist.name}
            url={playlist.source_url}
            platform={platformLabel(playlist.source)}
            onSynced={() => void lib.reloadPlaylistTracks()}
          />
        {/key}
      {/if}
      {#if inReview > 0}
        <p class="in-review">
          {inReview === lib.drillPlaylistTracks.length ? 'All' : inReview.toLocaleString()} of these tracks {inReview === 1 ? 'is' : 'are'} dimmed until you add {inReview === 1 ? 'it' : 'them'} to your library.
          {#if onNavigateReview}<button class="review-link" onclick={onNavigateReview}>Open Review</button>{/if}
        </p>
      {/if}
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

{:else}
  <PlaylistChoices />
{/if}

<style>
  .in-review { margin: 0 0 16px; font-size: 13px; line-height: 1.45; color: var(--muted); }
  .review-link { padding: 0; border: 0; background: none; color: var(--accent); font: inherit; font-weight: 500; cursor: pointer; }
  .review-link:hover { text-decoration: underline; }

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
    .col-album, .col-genre, .col-artists { display: none; }
    .review-link { min-height: 44px; }
    .pl-artist-m { display: block; margin-top: 2px; font-size: 13px; font-weight: 400; color: var(--muted); }
  }
</style>
