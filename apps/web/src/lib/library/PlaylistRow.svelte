<script lang="ts">
  import { downloadUrl, type PlaylistChoiceDto } from '../api';
  import PixelCover from '../PixelCover.svelte';
  import { isActive, setAutomatic, syncStatus } from './playlistSync';

  interface Props {
    playlist: PlaylistChoiceDto;
    /** Opens the playlist, once it is in the library. */
    onOpen: (e: MouseEvent) => void;
    onChange: () => Promise<void>;
  }
  let { playlist, onOpen, onChange }: Props = $props();

  let switching = $state(false);
  let failed: string | null = $state(null);

  const status = $derived(syncStatus(playlist.sync));
  const automatic = $derived(playlist.sync.schedule_id != null);
  const cover = $derived(playlist.cover ?? playlist.library?.cover ?? null);
  const about = $derived(
    [
      playlist.track_count != null && `${playlist.track_count.toLocaleString()} ${playlist.track_count === 1 ? 'track' : 'tracks'}`,
      playlist.owner && `by ${playlist.owner}`,
    ].filter(Boolean).join(' · '),
  );

  const canSync = $derived((playlist.library != null || automatic) && !isActive(playlist.sync));

  async function syncNow() {
    switching = true;
    failed = null;
    try {
      await downloadUrl(playlist.url);
    } catch {
      failed = "Couldn't start the sync. Try again.";
    }
    await onChange();
    switching = false;
  }

  async function toggle(input: HTMLInputElement) {
    switching = true;
    failed = null;
    try {
      await setAutomatic(playlist.url, playlist.name, playlist.sync);
    } catch {
      failed = "Couldn't change automatic sync. Try again.";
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
    <span class="state">
      {#if playlist.sync.last}
        <a class:problem={status.tone === 'problem'} href="#tasks/{playlist.sync.last.task_id}">
          {#if status.tone === 'busy'}<i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>{/if}{status.text}
        </a>
      {:else if status.text}
        {status.text}
      {/if}
      {#if canSync}<button class="btn-secondary btn-sm" disabled={switching} aria-label="Sync {playlist.name} now" onclick={syncNow}>Sync now</button>{/if}
    </span>
    <label class="toggle">
      <input type="checkbox" role="switch" class="switch" checked={automatic} disabled={switching} aria-label="Sync {playlist.name} automatically" onchange={(e) => void toggle(e.currentTarget)} />
    </label>
  </div>
  {#if failed}<p class="error" role="alert">{failed}</p>{/if}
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
  .state { display: inline-flex; align-items: center; justify-content: flex-end; gap: 12px; font-size: 13px; font-variant-numeric: tabular-nums; color: var(--muted); }
  .state a { display: inline-flex; align-items: center; gap: 6px; min-height: 36px; color: inherit; text-decoration: none; }
  .state a:hover { color: var(--text-bright); text-decoration: underline; text-underline-offset: 3px; }
  .state .pxi { font-size: 16px; }
  .state a.problem, .error { color: var(--error); }
  .error { margin: 0 0 12px 56px; font-size: 13px; }
  .toggle { display: grid; place-items: center; min-width: 44px; min-height: 44px; cursor: pointer; }

  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .row { grid-template-columns: 44px minmax(0, 1fr) auto; padding: 8px 0; }
    .toggle { grid-column: 3; grid-row: 1; }
    .state { grid-column: 2 / -1; grid-row: 2; justify-content: space-between; min-height: 44px; }
    .state a, .state button { min-height: 44px; }
    .state:empty { display: none; }
    .error { margin-left: 0; }
  }
</style>
