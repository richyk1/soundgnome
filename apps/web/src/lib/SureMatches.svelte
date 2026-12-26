<script lang="ts">
  // Approves many certain matches at once: a button, the list to look through and
  // untick, and the progress while the server adds them.
  import { onMount } from 'svelte';
  import { approveSureMatches, cancelTask, getSureMatches } from './api';
  import Dialog from './Dialog.svelte';
  import PixelCover from './PixelCover.svelte';
  import { roll } from './motion';
  import type { ApprovalDto, SureMatchDto } from './types';

  interface Props {
    /** Changes when the possible matches may have changed. */
    version: number;
    /** Tracks were added, so the list and counts are out of date. */
    onAdded: () => void;
  }
  let { version, onAdded }: Props = $props();

  let items: SureMatchDto[] = $state([]);
  let running: ApprovalDto | null = $state(null);
  let open = $state(false);
  /** What the dialog shows: it must not change while someone is reading it. */
  let shown: SureMatchDto[] = $state([]);
  let left: Set<number> = $state(new Set());
  let sending = $state(false);
  let cancelling = $state(false);
  let error: string | null = $state(null);
  let root: HTMLElement | undefined = $state();

  const chosen = $derived(shown.length - left.size);
  const tracks = (n: number) => `${n.toLocaleString()} ${n === 1 ? 'track' : 'tracks'}`;

  async function load() {
    const before = running;
    try {
      const now = await getSureMatches();
      items = now.items;
      running = now.running;
    } catch {
      return;
    }
    if (before && !running) {
      cancelling = false;
      onAdded();
    }
  }

  $effect(() => {
    void version;
    void load();
  });

  onMount(() => {
    const timer = setInterval(() => {
      if (running && !document.hidden && root?.offsetParent) void load();
    }, 2000);
    return () => clearInterval(timer);
  });

  function show() {
    shown = items;
    left = new Set();
    error = null;
    open = true;
  }

  function toggle(id: number) {
    const next = new Set(left);
    if (!next.delete(id)) next.add(id);
    left = next;
  }

  function toggleAll() {
    left = left.size === 0 ? new Set(shown.map((s) => s.track.id)) : new Set();
  }

  async function approve() {
    sending = true;
    error = null;
    try {
      running = await approveSureMatches(shown.map((s) => s.track.id).filter((id) => !left.has(id)));
      open = false;
    } catch {
      error = "Couldn't start adding them. Nothing was changed. Try again.";
    } finally {
      sending = false;
    }
  }

  async function cancel() {
    if (!running) return;
    cancelling = true;
    try {
      await cancelTask(running.task_id);
    } catch {
      cancelling = false;
    }
  }

  const names = (artists: { name: string }[]) => artists.map((a) => a.name).join(', ');
</script>

<div class="sure" bind:this={root}>
  {#if running}
    <p class="progress" role="status">
      <i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>
      <span>Adding to your library, <span class="num" use:roll={running.progress}>{running.progress.toLocaleString()}</span> of {tracks(running.total)} done. You can leave this page.</span>
    </p>
    <button class="btn-secondary btn-sm" onclick={cancel} disabled={cancelling}>{cancelling ? 'Stopping' : 'Stop'}</button>
  {:else if items.length > 0}
    <p class="offer">{tracks(items.length)} here {items.length === 1 ? 'is' : 'are'} at least 90% sure by sound, with the same name and length.</p>
    <button class="btn-secondary btn-sm" onclick={show}>Look through and add</button>
  {/if}
</div>

<Dialog {open} onClose={() => (open = false)} title="Add sure matches" width={760}>
  <p class="intro">Untick any that look wrong. They stay in Review.</p>
  <label class="row all">
    <input
      type="checkbox"
      checked={left.size === 0}
      indeterminate={left.size > 0 && chosen > 0}
      onchange={toggleAll}
    />
    <span>All {tracks(shown.length)}</span>
  </label>
  <ul>
    {#each shown as { track, candidate } (track.id)}
      <li>
        <label class="row" class:off={left.has(track.id)}>
          <input type="checkbox" checked={!left.has(track.id)} onchange={() => toggle(track.id)} />
          <span class="cover"><PixelCover src={track.cover} seed="track:{track.id}" alt="" /></span>
          <span class="names">
            <span class="new">{candidate.title}</span>
            <span class="sub">{names(candidate.artists)}{#if candidate.album}{' · '}{candidate.album.title}{/if}</span>
            <span class="was">Now: {track.title}, {names(track.artists)}</span>
          </span>
          <span class="score">{Math.round(candidate.score * 100)}%</span>
        </label>
      </li>
    {/each}
  </ul>
  <footer>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <button class="btn-secondary" onclick={() => (open = false)}>Cancel</button>
    <button class="btn-primary" onclick={approve} disabled={chosen === 0 || sending}>
      {chosen === 0 ? 'Add to library' : `Add ${tracks(chosen)}`}
    </button>
  </footer>
</Dialog>

<style>
  .sure { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 16px; }
  .sure:empty { display: none; }
  .offer, .progress { margin: 0; font-size: 14px; line-height: 1.45; color: var(--text); }
  .progress { display: flex; align-items: flex-start; gap: 8px; }
  .progress .pxi { flex: none; font-size: 16px; line-height: 20px; }
  .num { display: inline-block; font-variant-numeric: tabular-nums; }

  .intro { margin: 8px 0 4px; font-size: 14px; color: var(--muted); }
  ul { list-style: none; margin: 0; padding: 0; }
  /* Hundreds of rows: the ones out of view are not laid out. */
  li { content-visibility: auto; contain-intrinsic-size: auto 84px; border-top: 1px solid var(--border-soft); }
  .row { display: flex; align-items: center; gap: 12px; padding: 10px 0; cursor: pointer; }
  .row.all { min-height: 24px; font-size: 14px; font-weight: 500; }
  input[type='checkbox'] { flex: none; width: 18px; height: 18px; min-width: 0; min-height: 0; margin: 0; accent-color: var(--accent); cursor: pointer; }
  .cover { flex: none; width: 44px; height: 44px; overflow: hidden; border-radius: var(--radius-control); }
  .names { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px; overflow-wrap: anywhere; }
  .new { font-size: 14px; font-weight: 500; color: var(--text-bright); }
  .sub { font-size: 13px; color: var(--text); }
  .was { font-size: 13px; color: var(--muted); }
  .score { flex: none; font-size: 13px; font-variant-numeric: tabular-nums; color: var(--muted); }
  .off .cover { opacity: 0.4; }
  .off .new, .off .sub { color: var(--muted); }

  footer {
    position: sticky;
    bottom: 0;
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 8px;
    margin: 0 -24px -24px;
    padding: 12px 24px;
    border-top: 1px solid var(--border);
    background: var(--float);
  }
  .error { flex: 1 1 100%; margin: 0; font-size: 13px; color: var(--error); }

  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .sure button { min-height: 44px; }
    .row.all { min-height: 44px; padding: 0; }
    footer { margin: 0 -16px -20px; padding: 12px 16px; }
    footer button { flex: 1; min-height: 44px; }
  }
</style>
