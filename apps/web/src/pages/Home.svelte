<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { fade, fly, slide } from 'svelte/transition';
  import { flip } from 'svelte/animate';
  import { downloadUrl, getRecentTracks, getProviders } from '../lib/api';
  import type { DownloadResult, RecentTrack } from '../lib/api';
  import { duration } from '../lib/motion';
  import PixelCover from '../lib/PixelCover.svelte';
  import { trackCoverSeed } from '../lib/pixel-art';

  let { onNavigateTasks = undefined }: { onNavigateTasks?: () => void } = $props();

  let url = $state('');
  /** The button moves idle, working, done and back. */
  let phase: 'idle' | 'working' | 'done' = $state('idle');
  let doneTimer: number | undefined;
  let result: DownloadResult | null = $state(null);
  let error: string | null = $state(null);

  let recentTracks: RecentTrack[] = $state([]);
  let recentLoading = $state(true);
  let providers: string[] = $state([]);

  let visibleRecent = $derived(recentTracks.filter((t) => !t.needs_validation));

  const SOURCES: [RegExp, string][] = [
    [/(^|\.)music\.youtube\.com$/, 'YouTube Music'],
    [/(^|\.)(youtube\.com|youtu\.be)$/, 'YouTube'],
    [/(^|\.)(spotify\.com|spotify\.link)$/, 'Spotify'],
    [/(^|\.)(soundcloud\.com|snd\.sc)$/, 'SoundCloud'],
  ];

  /** The service a pasted link belongs to, once it is a complete link. */
  let source = $derived.by(() => {
    let host: string;
    try {
      host = new URL(url.trim()).hostname.toLowerCase();
    } catch {
      return null;
    }
    const name = SOURCES.find(([pattern]) => pattern.test(host))?.[1];
    return name && (providers.length === 0 || providers.includes(name)) ? name : null;
  });

  async function loadRecent() {
    try {
      recentTracks = await getRecentTracks(20);
    } catch {
      // silently fail if API not up
    } finally {
      recentLoading = false;
    }
  }

  onMount(() => {
    loadRecent();
    getProviders().then((p) => {
      providers = p;
    });
  });
  onDestroy(() => window.clearTimeout(doneTimer));

  async function handleSubmit(e: SubmitEvent) {
    e.preventDefault();
    if (!url.trim() || phase === 'working') return;
    window.clearTimeout(doneTimer);
    phase = 'working';
    result = null;
    error = null;
    try {
      result = await downloadUrl(url.trim());
      url = '';
      phase = 'done';
      doneTimer = window.setTimeout(() => (phase = 'idle'), 1600);
      await loadRecent();
    } catch (err: unknown) {
      phase = 'idle';
      error = err instanceof Error ? err.message : String(err);
    }
  }

  function formatDuration(s: number | null): string {
    if (!s) return '';
    return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
  }

  function coverUrl(t: RecentTrack): string | null {
    return t.cover && /^(https?:\/\/|\/)/.test(t.cover) ? t.cover : null;
  }
</script>

<div class="download-page">
  <h1>Download</h1>

  <form class="downloader" onsubmit={handleSubmit}>
    <div class="url-field">
      <input
        type="url"
        placeholder="Paste a music link"
        bind:value={url}
        disabled={phase === 'working'}
        class:has-source={source !== null}
        autocomplete="off"
        spellcheck="false"
        aria-label="Track, album, or playlist link"
      />
      {#if source}
        <span class="source" transition:fade={{ duration: duration(120) }}>{source}</span>
      {/if}
    </div>
    <button
      type="submit"
      class="btn-primary download-btn"
      class:done={phase === 'done'}
      disabled={phase === 'working' || (phase === 'idle' && !url.trim())}
      aria-busy={phase === 'working'}
    >
      {#key phase}
        <span class="btn-state" in:fly={{ y: 4, duration: duration(150) }}>
          {#if phase === 'working'}
            <i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Downloading
          {:else if phase === 'done'}
            <i class="pxi pxi-check" aria-hidden="true"></i>Added
          {:else}
            Download
          {/if}
        </span>
      {/key}
    </button>
  </form>

  {#if error}
    <div class="callout callout-error" role="alert">
      <i class="pxi pxi-square-alert" aria-hidden="true"></i>
      <div class="callout-body">
        <strong>Couldn't download that link.</strong>
        <span>{error}</span>
      </div>
    </div>
  {/if}

  <div class="outcome" role="status">
    {#if result && phase !== 'working'}
      {#if result.type === 'playlist'}
        <p>
          Playlist sync started.
          {#if onNavigateTasks}
            <button type="button" class="link-inline" onclick={onNavigateTasks}>See progress</button>
          {/if}
        </p>
      {:else if result.needs_validation}
        <p>“{result.title}” needs a quick check in Data quality before it joins your library.</p>
      {/if}
    {/if}
  </div>

  <section class="recent" aria-labelledby="recent-heading">
    <div class="recent-header">
      <h2 id="recent-heading">Recent downloads</h2>
      {#if onNavigateTasks}
        <button type="button" class="link-btn" onclick={onNavigateTasks}>Activity</button>
      {/if}
    </div>

    {#if recentLoading}
      <ul class="track-list" aria-hidden="true">
        {#each { length: 5 } as _}
          <li class="track-row">
            <div class="cover-wrap row-cover sk"></div>
            <div class="track-info">
              <span class="sk sk-title"></span>
              <span class="sk sk-sub"></span>
            </div>
          </li>
        {/each}
      </ul>
    {:else if visibleRecent.length === 0}
      <p class="empty-note">Downloads will appear here.</p>
    {:else}
      <ul class="track-list">
        {#each visibleRecent as track (track.id)}
          <li
            class="track-row"
            animate:flip={{ duration: duration(220) }}
            in:slide={{ duration: duration(220) }}
          >
            <div class="cover-wrap row-cover">
              <PixelCover src={coverUrl(track)} seed={trackCoverSeed(track)} />
            </div>
            <div class="track-info">
              <span class="track-title">{track.title}</span>
              <span class="track-artists">
                {track.artists.map((a) => a.name).join(', ')}{track.album
                  ? ` · ${track.album.title}`
                  : ''}
              </span>
            </div>
            {#if track.duration}
              <span class="duration">{formatDuration(track.duration)}</span>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </section>
</div>

<style>
  .download-page {
    width: 100%;
    max-width: calc(760px + 2 * var(--space-page));
    box-sizing: border-box;
    padding: var(--space-page);
    display: flex;
    flex-direction: column;
    gap: 20px;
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

  /* The job: paste, press Download. */
  .downloader {
    display: flex;
    gap: 12px;
  }
  .url-field {
    position: relative;
    flex: 1;
    min-width: 0;
  }
  .url-field input { min-height: 48px; }
  .url-field input.has-source { padding-right: 112px; }
  .url-field input:disabled { opacity: 0.6; }
  .source {
    position: absolute;
    top: 50%;
    right: 14px;
    translate: 0 -50%;
    font-size: 13px;
    color: var(--muted);
    pointer-events: none;
  }
  .download-btn {
    min-width: 148px;
    min-height: 48px;
    overflow: hidden;
  }
  .download-btn:disabled.done,
  .download-btn:disabled[aria-busy='true'] { opacity: 1; }
  .btn-state {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }

  /* An empty status region keeps no gap of its own. */
  .outcome:not(:has(p)) { margin-top: -20px; }
  .outcome p {
    margin: 0;
    font-size: 14px;
    line-height: 1.45;
    color: var(--muted);
  }
  .link-inline {
    padding: 0;
    border: none;
    background: none;
    font: inherit;
    font-weight: 500;
    color: var(--accent);
    text-decoration: underline;
    text-underline-offset: 2px;
    cursor: pointer;
  }
  .link-inline:hover { color: var(--accent-2); }

  /* Recent downloads: plain rows. */
  .recent { display: flex; flex-direction: column; }
  .recent-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--border);
  }
  h2 {
    margin: 0;
    font-size: 16px;
    font-weight: 600;
    letter-spacing: -0.02em;
  }
  .link-btn {
    min-height: 32px;
    padding: 0 4px;
    border: none;
    border-radius: var(--radius-chip);
    background: none;
    color: var(--muted);
    font-family: inherit;
    font-size: 13px;
    font-weight: 500;
    cursor: pointer;
  }
  .link-btn:hover { color: var(--text-bright); }
  .empty-note {
    margin: 0;
    padding: 24px 0;
    font-size: 14px;
    color: var(--muted);
  }

  .track-list {
    list-style: none;
    padding: 0;
    margin: 0;
  }
  .track-row {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 56px;
    padding: 8px 4px;
    border-bottom: 1px solid var(--border-soft);
  }
  .row-cover {
    flex-shrink: 0;
    width: 40px;
    height: 40px;
    border-radius: var(--radius-chip);
  }
  .track-info {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .track-title {
    font-size: 14px;
    font-weight: 500;
    line-height: 1.35;
    color: var(--text-bright);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .track-artists {
    font-size: 13px;
    line-height: 1.35;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .duration {
    flex-shrink: 0;
    font-size: 13px;
    font-variant-numeric: tabular-nums;
    color: var(--muted);
  }

  .sk-title { display: block; width: 40%; height: 12px; }
  .sk-sub { display: block; width: 24%; height: 10px; margin-top: 6px; }

  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .downloader { flex-direction: column; }
    .url-field input { min-height: 52px; }
    .download-btn { min-height: 48px; }
    .link-btn { min-height: 44px; }
  }
</style>
