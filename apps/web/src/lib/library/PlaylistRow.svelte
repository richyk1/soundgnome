<script lang="ts">
  import { slide } from 'svelte/transition';
  import type { PlaylistChoiceDto } from '../api';
  import { duration } from '../motion';
  import PixelCover from '../PixelCover.svelte';
  import { setAutomatic, syncStatus } from './playlistSync';
  import SyncDetails from './SyncDetails.svelte';

  interface Props {
    playlist: PlaylistChoiceDto;
    platform: string;
    /** Opens the playlist, once it is in the library. */
    onOpen: (e: MouseEvent) => void;
    onChange: () => Promise<void>;
  }
  let { playlist, platform, onOpen, onChange }: Props = $props();

  let open = $state(false);
  let switching = $state(false);
  let failed = $state(false);

  const id = $props.id();
  const status = $derived(syncStatus(playlist.sync));
  const automatic = $derived(playlist.sync.schedule_id != null);
  const cover = $derived(playlist.cover ?? playlist.library?.cover ?? null);
  const about = $derived(
    [
      playlist.track_count != null && `${playlist.track_count.toLocaleString()} ${playlist.track_count === 1 ? 'track' : 'tracks'}`,
      playlist.owner && `by ${playlist.owner}`,
    ].filter(Boolean).join(' · '),
  );

  async function toggle(input: HTMLInputElement) {
    switching = true;
    failed = false;
    try {
      await setAutomatic(playlist.url, playlist.name, playlist.sync);
    } catch {
      failed = true;
    }
    await onChange();
    input.checked = playlist.sync.schedule_id != null;
    switching = false;
  }
</script>

<li>
  <div class="row">
    <span class="cover cover-wrap"><PixelCover src={cover && /^https?:/.test(cover) ? cover : null} seed="playlist:{playlist.library?.id ?? playlist.url}" alt="" /></span>
    <div class="main">
      {#if playlist.library}
        <button class="title open" onclick={onOpen}>{playlist.name}</button>
      {:else}
        <span class="title">{playlist.name}</span>
      {/if}
      {#if about}<span class="about">{about}</span>{/if}
    </div>
    <button class="state" class:problem={status.tone === 'problem'} aria-expanded={open} aria-controls="d-{id}" onclick={() => (open = !open)}>
      {#if status.tone === 'busy'}<i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>{/if}
      <span>{status.text || 'Details'}</span>
      <i class="pxi {open ? 'pxi-chevron-up' : 'pxi-chevron-down'}" aria-hidden="true"></i>
    </button>
    <label class="toggle">
      <input type="checkbox" role="switch" class="switch" checked={automatic} disabled={switching} aria-label="Sync {playlist.name} automatically" onchange={(e) => void toggle(e.currentTarget)} />
    </label>
  </div>
  {#if failed}<p class="error" role="alert">Couldn't change automatic sync. Try again.</p>{/if}
  {#if open}
    <div class="panel" id="d-{id}" transition:slide={{ duration: duration(180) }}>
      <SyncDetails url={playlist.url} {platform} sync={playlist.sync} {onChange} />
    </div>
  {/if}
</li>

<style>
  li { border-top: 1px solid var(--border-soft); }
  .row { display: grid; grid-template-columns: 44px minmax(0, 1fr) auto auto; align-items: center; gap: 4px 12px; min-height: 64px; }
  .cover { width: 44px; height: 44px; overflow: hidden; border-radius: var(--radius-control); }
  .main { display: flex; flex-direction: column; align-items: flex-start; gap: 1px; min-width: 0; }
  .title { max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 14px; font-weight: 500; color: var(--text-bright); }
  .open { position: relative; min-height: 0; padding: 0; border: 0; background: none; font-family: inherit; text-align: left; cursor: pointer; }
  /* A taller target than the text, without moving the lines apart. */
  .open::after { content: ''; position: absolute; inset: -12px 0; }
  .open:hover { text-decoration: underline; }
  .about { max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 13px; font-variant-numeric: tabular-nums; color: var(--muted); }
  .state { display: inline-flex; align-items: center; gap: 6px; min-height: 36px; padding: 0 8px; border: 0; border-radius: var(--radius-control); background: none; color: var(--muted); font: inherit; font-size: 13px; font-variant-numeric: tabular-nums; cursor: pointer; }
  .state:hover { background: var(--surface-2); color: var(--text-bright); }
  .state .pxi { font-size: 16px; }
  .problem, .error { color: var(--error); }
  .error { margin: 0 0 12px 56px; font-size: 13px; }
  .toggle { display: grid; place-items: center; min-width: 44px; min-height: 44px; cursor: pointer; }
  .panel { padding: 4px 0 18px 56px; }

  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .row { grid-template-columns: 44px minmax(0, 1fr) auto; padding: 8px 0; }
    .toggle { grid-column: 3; grid-row: 1; }
    .state { grid-column: 2 / -1; grid-row: 2; justify-self: start; min-height: 44px; margin-left: -8px; }
    .panel { padding-left: 0; }
    .error { margin-left: 0; }
  }
</style>
