<script lang="ts">
  import { getContext, onMount } from 'svelte';
  import { flip } from 'svelte/animate';
  import type { LibraryTrackDto } from '../types';
  import { lib, LIBRARY_PLAYER, type LibraryPlayer } from './store.svelte';
  import PixelCover from '../PixelCover.svelte';
  import PlaylistLabels from './PlaylistLabels.svelte';
  import { loadLabels } from './labels.svelte';
  import QualityBadge, { qualityDetail } from './QualityBadge.svelte';
  import { trackCoverSeed } from '../pixel-art';
  import { pop, collapse, duration } from '../motion';
  import { phone } from '../viewport.svelte';

  let { tracks, showAlbumCol = true, showDelete = false, animateLeave = false }: {
    tracks: LibraryTrackDto[];
    showAlbumCol?: boolean;
    showDelete?: boolean;
    /** Rows the user takes out of the list (unrating in Liked) close up instead of vanishing. */
    animateLeave?: boolean;
  } = $props();

  const player = getContext<LibraryPlayer | undefined>(LIBRARY_PLAYER);

  onMount(() => void loadLabels());

  function coverUrl(t: LibraryTrackDto): string | null {
    return t.cover && /^(https?:\/\/|\/)/.test(t.cover) ? t.cover : null;
  }
  /** Secondary line: artist, then album (when shown) or genre. */
  function secondary(t: LibraryTrackDto): string {
    const artist = t.artists.map((a) => a.name).join(', ') || '\u2014';
    const extra = showAlbumCol && t.album?.title ? t.album.title : t.genre;
    return extra ? `${artist} · ${extra}` : artist;
  }

  function rowProps(t: LibraryTrackDto) {
    const current = player?.isCurrent(t.id);
    const playable = !!(player && t.file_path);
    return {
      class: ['trow', (t.needs_validation || !t.file_path) && 'unavailable', current && 'playing', playable && 'playable']
        .filter(Boolean)
        .join(' '),
      onmouseenter: () => { lib.hoveredItem = { type: 'track', id: t.id }; },
      onmouseleave: () => { lib.hoveredItem = null; },
      onclick: () => { if (playable) player!.play(t, tracks); },
    };
  }
</script>

{#snippet rowBody(t: LibraryTrackDto)}
  <div class="cover-wrap trow-art">
    <PixelCover src={coverUrl(t)} seed={trackCoverSeed(t)} />
    {#if player && t.file_path}
      <!-- The row itself plays on click; this is the keyboard and screen reader way in. -->
      <button class="trow-play" aria-label={`${player.isPlaying(t.id) ? 'Pause' : 'Play'} ${t.title}`}>
        <i class="pxi {player.isPlaying(t.id) ? 'pxi-pause' : 'pxi-play'}" aria-hidden="true" use:pop={player.isPlaying(t.id)}></i>
      </button>
    {/if}
  </div>

  <div class="trow-main">
    <span class="trow-title">
      <span class="trow-title-text">{t.title}</span>
      {#if player?.isCurrent(t.id)}<i class="pxi pxi-volume-3 trow-live" aria-hidden="true"></i>{/if}
      {#if t.needs_validation}<span class="trow-dot" title="Needs review"></span>{/if}
    </span>
    <span class="trow-sub">{secondary(t)}</span>
  </div>

  <PlaylistLabels trackId={t.id} />
  <QualityBadge quality={t.quality} />
  <span class="trow-dur" title={qualityDetail(t.quality) || undefined}>{lib.fmtDuration(t.duration)}</span>

  {#if phone.current}
    <!-- Phones: rate in Now Playing, edit on desktop. The set rating still shows. -->
    <span class="trow-mark">
      {#if t.rating}
        <i class="pxi {t.rating === 'liked' ? 'pxi-thumbs-up trow-mark-liked' : 'pxi-thumbs-down trow-mark-disliked'}" role="img" aria-label={t.rating === 'liked' ? 'Liked' : 'Disliked'}></i>
      {/if}
    </span>
    {#if showDelete}
      <button class="btn-rate trow-delete" aria-label={`Delete ${t.title}`} onclick={(e) => { e.stopPropagation(); lib.handleDeleteTrack(t.id); }}><i class="pxi pxi-trash" aria-hidden="true"></i></button>
    {/if}
  {:else}
    <div class="trow-actions">
      <button class="btn-rate trow-edit" title="Edit (E)" aria-label={`Edit ${t.title}`} onclick={(e) => { e.stopPropagation(); lib.startEditTrack(t); }}><i class="pxi pxi-pencil" aria-hidden="true"></i></button>
      {#if showDelete}
        <button class="btn-rate trow-edit trow-delete" title="Delete" aria-label={`Delete ${t.title}`} onclick={(e) => { e.stopPropagation(); lib.handleDeleteTrack(t.id); }}><i class="pxi pxi-trash" aria-hidden="true"></i></button>
      {/if}
      <button
        class="btn-rate rate"
        class:set={t.rating === 'liked'}
        class:active-like={t.rating === 'liked'}
        title="Like"
        aria-label="Like"
        aria-pressed={t.rating === 'liked'}
        onclick={(e) => { e.stopPropagation(); lib.setRating(t, t.rating === 'liked' ? null : 'liked'); }}
      ><i class="pxi pxi-thumbs-up" aria-hidden="true" use:pop={t.rating === 'liked'}></i></button>
      <button
        class="btn-rate rate"
        class:set={t.rating === 'disliked'}
        class:active-dislike={t.rating === 'disliked'}
        title="Dislike"
        aria-label="Dislike"
        aria-pressed={t.rating === 'disliked'}
        onclick={(e) => { e.stopPropagation(); lib.setRating(t, t.rating === 'disliked' ? null : 'disliked'); }}
      ><i class="pxi pxi-thumbs-down" aria-hidden="true" use:pop={t.rating === 'disliked'}></i></button>
    </div>
  {/if}
{/snippet}

<div class="track-list">
  {#if animateLeave}
    {#each tracks as t (t.id)}
      <!-- svelte-ignore a11y_click_events_have_key_events a11y_no_static_element_interactions -->
      <div {...rowProps(t)} animate:flip={{ duration: duration(220) }} out:collapse>
        {@render rowBody(t)}
      </div>
    {/each}
  {:else}
    {#each tracks as t (t.id)}
      <!-- svelte-ignore a11y_click_events_have_key_events a11y_no_static_element_interactions -->
      <div {...rowProps(t)}>
        {@render rowBody(t)}
      </div>
    {/each}
  {/if}
</div>

<style>
  .track-list { display: flex; flex-direction: column; }

  .trow {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 8px 10px;
    border-radius: var(--radius-control);
    min-width: 0;
    /* Paint-only feedback: rows are long lists, so no transforms. */
    transition: background-color var(--motion-fast) var(--ease-out);
    /* Skip layout/paint for rows outside the viewport so a multi-thousand-row
       list scrolls and re-renders cheaply without a virtual-list library.
       `auto` lets the browser remember each row's real height once measured. */
    content-visibility: auto;
    /* Content-box height (the 40px cover); padding is added on top. */
    contain-intrinsic-size: auto 40px;
  }
  .trow.playable { cursor: pointer; }
  .trow:hover { background: var(--surface); }
  /* The playing row: tinted ground, cyan title, glyph on the cover. */
  .trow.playing,
  .trow.playing:hover { background: color-mix(in srgb, var(--live) 9%, transparent); }
  .trow.unavailable .trow-art,
  .trow.unavailable .trow-main,
  .trow.unavailable .trow-dur {
    opacity: 0.45;
  }
  .trow.unavailable .trow-art { filter: grayscale(0.85); }
  .trow.unavailable .trow-title-text { color: var(--muted); }

  .trow-art {
    flex: 0 0 auto;
    width: 40px;
    height: 40px;
    border-radius: var(--radius-chip);
  }
  .trow-play {
    position: absolute;
    inset: 0;
    z-index: 1;
    display: flex;
    opacity: 0;
    align-items: center;
    justify-content: center;
    min-width: 0;
    min-height: 0;
    padding: 0;
    border: 0;
    border-radius: inherit;
    background: color-mix(in srgb, var(--bg) 64%, transparent);
    color: var(--text-bright);
    font-size: 16px;
    cursor: pointer;
    scale: none;
  }
  .trow.playing .trow-play { color: var(--live); }
  /* Hidden with opacity, not display, so keyboard focus can still land on it. */
  .trow.playable:hover .trow-play,
  .trow.playing .trow-play,
  .trow-play:focus-visible { opacity: 1; }
  /* Inside the cover, which clips anything beyond its edge. */
  .trow-play:focus-visible { outline-offset: -2px; }

  .trow-main { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .trow-title {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .trow-title-text {
    font-size: 14px;
    font-weight: 500;
    line-height: 1.35;
    color: var(--text-bright);
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    transition: color var(--motion-fast) var(--ease-out);
  }
  .trow.playing .trow-title-text { color: var(--live); }
  .trow-live { flex: 0 0 auto; font-size: 16px; color: var(--live); }
  .trow-dot {
    flex: 0 0 auto;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--warning);
  }
  .trow-sub {
    font-size: 13px;
    line-height: 1.35;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .trow-dur {
    flex: 0 0 auto;
    min-width: 3em;
    font-size: 13px;
    color: var(--muted);
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  /* Fixed width so durations line up whether or not the row is hovered. */
  .trow-actions {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 2px;
  }
  .trow-actions .btn-rate { width: 32px; height: 32px; padding: 0; }
  .trow-actions .btn-rate .pxi { display: block; }
  /* The pencil waits for the row; an unset thumb stays visible in muted ink (3:1 or better). */
  .trow-actions .trow-edit { opacity: 0; }
  .trow:hover .trow-actions .trow-edit,
  .trow:focus-within .trow-actions .trow-edit { opacity: 1; }
  .trow:hover .rate:not(.set),
  .trow:focus-within .rate:not(.set) { color: var(--text); }
  .trow-delete:hover { color: var(--error); }
  .trow-actions .btn-rate { transition: opacity var(--motion-fast) var(--ease-out), background-color var(--motion-fast) var(--ease-out), color var(--motion-fast) var(--ease-out); }

  /* The slot is always there, so durations line up whether or not a track is rated. */
  .trow-mark { flex: 0 0 16px; width: 16px; height: 16px; font-size: 16px; line-height: 1; }
  .trow-mark-liked { color: var(--accent); }
  .trow-mark-disliked { color: var(--text-bright); }

  /* ── Phones: artwork-led cozy list, tap to play ────────────────────────── */
  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .trow {
      gap: 12px;
      padding: 6px 0;
      border-radius: 0;
    }
    .trow-delete { flex: 0 0 auto; }
  }
</style>
