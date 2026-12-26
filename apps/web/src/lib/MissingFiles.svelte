<script lang="ts">
  import { onMount } from 'svelte';
  import { flip } from 'svelte/animate';
  import { fly, slide } from 'svelte/transition';
  import { getMissingTracks, resyncTrack, type MissingTrackDto } from './api';
  import { collapse, duration, roll } from './motion';
  import { failure } from './reasons';

  let tracks = $state<MissingTrackDto[]>([]);
  let loading = $state(true);
  let error: string | null = $state(null);

  // Each row works on its own, so several can download at once.
  let phases: Record<number, 'working' | 'done'> = $state({});
  let rowErrors: Record<number, string> = $state({});

  async function load() {
    loading = true;
    error = null;
    try {
      tracks = await getMissingTracks();
    } catch (e: unknown) {
      error = failure('check your library', e);
    } finally {
      loading = false;
    }
  }

  onMount(load);

  function meta(t: MissingTrackDto): string {
    return [t.artists.join(', '), t.album].filter(Boolean).join(' · ');
  }

  // The path inside the library folder, not where that folder sits on the server.
  function inLibrary(path: string): string {
    const clean = path.replace(/\/\.\//g, '/');
    const at = clean.indexOf('/library/');
    return at >= 0 ? clean.slice(at + '/library/'.length) : clean;
  }

  // Working, then done, then the row closes up.
  async function download(id: number) {
    if (phases[id]) return;
    phases[id] = 'working';
    delete rowErrors[id];
    try {
      await resyncTrack(id);
    } catch (e: unknown) {
      delete phases[id];
      rowErrors[id] = failure('download this track again', e);
      return;
    }
    phases[id] = 'done';
    await new Promise((resolve) => setTimeout(resolve, 420));
    tracks = tracks.filter((x) => x.id !== id);
    delete phases[id];
  }
</script>

<section class="mf">
  <header class="mf-head">
    <p class="mf-summary">
      {#if loading && tracks.length === 0}
        Checking your library
      {:else if error}
        Couldn't check your library
      {:else if tracks.length === 0}
        No files are missing
      {:else}
        <span use:roll={tracks.length}>{tracks.length}</span>
        {tracks.length === 1 ? 'track is' : 'tracks are'} missing their file
      {/if}
    </p>
    <button class="btn-secondary btn-sm" onclick={load} disabled={loading}>Refresh</button>
  </header>

  {#if loading && tracks.length === 0}
    <ul class="mf-list" aria-hidden="true">
      {#each { length: 3 } as _}
        <li class="mf-row">
          <div class="mf-main">
            <span class="sk sk-title"></span>
            <span class="sk sk-meta"></span>
          </div>
        </li>
      {/each}
    </ul>
  {:else if error}
    <div class="callout callout-error" role="alert">
      <i class="pxi pxi-square-alert" aria-hidden="true"></i>
      <div class="callout-body"><strong>{error}</strong></div>
    </div>
  {:else if tracks.length > 0}
    <ul class="mf-list">
      {#each tracks as t (t.id)}
        {@const phase = phases[t.id!] ?? 'idle'}
        <li class="mf-row" animate:flip={{ duration: duration(220) }} out:collapse={{ ms: 200 }}>
          <div class="mf-line">
            <div class="mf-main">
              <span class="mf-title">{t.title}</span>
              {#if meta(t)}<span class="mf-meta">{meta(t)}</span>{/if}
              {#if t.file_path}<span class="mf-path">{inLibrary(t.file_path)}</span>{/if}
            </div>
            {#if t.id != null && t.source_url}
              <button
                type="button"
                class="btn-secondary btn-sm mf-act"
                aria-busy={phase === 'working'}
                onclick={() => download(t.id!)}
              >
                {#key phase}
                  <span class="act-in" in:fly={{ y: 4, duration: duration(150) }}>
                    {#if phase === 'working'}
                      <i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Downloading
                    {:else if phase === 'done'}
                      <i class="pxi pxi-check" aria-hidden="true"></i>Done
                    {:else}
                      Download again
                    {/if}
                  </span>
                {/key}
              </button>
            {:else}
              <span class="mf-nosrc">No source to download from</span>
            {/if}
          </div>
          {#if rowErrors[t.id!]}
            <p class="mf-error" role="alert" transition:slide={{ duration: duration(160) }}>{rowErrors[t.id!]}</p>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  .mf {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .mf-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }
  .mf-summary {
    margin: 0;
    font-size: 16px;
    font-weight: 600;
    line-height: 1.3;
    font-variant-numeric: tabular-nums;
    color: var(--text-bright);
  }
  .mf-list {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    list-style: none;
    border-top: 1px solid var(--border-soft);
  }
  .mf-row {
    padding: 12px 0;
    border-bottom: 1px solid var(--border-soft);
  }
  .mf-line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }
  .mf-main {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .sk-title { display: block; width: 38%; height: 14px; }
  .sk-meta { display: block; width: 24%; height: 12px; margin-top: 4px; }
  .mf-title {
    font-size: 14px;
    font-weight: 500;
    line-height: 1.35;
    color: var(--text-bright);
    overflow-wrap: anywhere;
  }
  .mf-meta {
    font-size: 13px;
    line-height: 1.35;
    color: var(--muted);
  }
  .mf-path {
    margin-top: 2px;
    overflow: hidden;
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--muted-2);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .mf-nosrc {
    flex-shrink: 0;
    font-size: 13px;
    color: var(--muted-2);
  }
  .mf-act { flex-shrink: 0; min-width: 120px; overflow: hidden; }
  .act-in { display: inline-flex; align-items: center; gap: 6px; }
  .mf-error {
    margin: 8px 0 0;
    font-size: 13px;
    line-height: 1.45;
    color: var(--error);
    overflow-wrap: anywhere;
  }

  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .mf-line { flex-wrap: wrap; }
    .mf-main { flex: 1 1 100%; }
    .mf-title, .mf-meta { overflow-wrap: anywhere; }
    .mf-act { min-height: 44px; margin-left: auto; }
  }
</style>
