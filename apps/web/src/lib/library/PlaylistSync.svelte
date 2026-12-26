<script lang="ts">
  // The sync panel on a playlist's own page.
  import { onMount } from 'svelte';
  import { getPlaylistSync, type PlaylistSyncDto } from '../api';
  import { isActive, setAutomatic, syncStatus } from './playlistSync';
  import SyncDetails from './SyncDetails.svelte';

  interface Props {
    playlistId: number;
    name: string;
    url: string;
    platform: string;
    /** A sync that was running has ended, so the tracks may have changed. */
    onSynced: () => void;
  }
  let { playlistId, name, url, platform, onSynced }: Props = $props();

  let sync: PlaylistSyncDto | null = $state(null);
  let failed = $state(false);
  let switching = $state(false);

  const status = $derived(sync ? syncStatus(sync) : null);

  async function load() {
    const wasActive = sync != null && isActive(sync);
    try {
      sync = await getPlaylistSync(playlistId);
    } catch {
      return; // Keep what is shown; the next round will do.
    }
    if (wasActive && !isActive(sync)) onSynced();
  }

  onMount(() => {
    void load();
    const timer = setInterval(() => { if (sync && isActive(sync) && !document.hidden) void load(); }, 2500);
    return () => clearInterval(timer);
  });

  async function toggle(input: HTMLInputElement) {
    if (!sync) return;
    switching = true;
    failed = false;
    try {
      await setAutomatic(url, name, sync);
    } catch {
      failed = true;
    }
    await load();
    input.checked = sync.schedule_id != null;
    switching = false;
  }
</script>

{#if sync && status}
  <section class="sync" aria-label="Sync">
    <label class="auto">
      <input type="checkbox" role="switch" class="switch" checked={sync.schedule_id != null} disabled={switching} onchange={(e) => void toggle(e.currentTarget)} />
      <span class="name">Sync automatically</span>
      <span class="stand" class:problem={status.tone === 'problem'} role="status">
        {#if status.tone === 'busy'}<i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>{/if}{status.text}
      </span>
    </label>
    {#if failed}<p class="error" role="alert">Couldn't change automatic sync. Try again.</p>{/if}
    <SyncDetails {url} {platform} {sync} onChange={load} />
  </section>
{/if}

<style>
  .sync { display: flex; flex-direction: column; gap: 14px; margin: 0 0 24px; padding: 16px 0; border-block: 1px solid var(--border-soft); }
  .auto { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 12px; align-self: flex-start; cursor: pointer; }
  .name { font-size: 14px; font-weight: 500; color: var(--text-bright); }
  .stand { display: inline-flex; align-items: center; gap: 6px; font-size: 13px; font-variant-numeric: tabular-nums; color: var(--muted); }
  .problem, .error { color: var(--error); }
  .error { margin: 0; font-size: 13px; }
  @media (max-width: 860px), (hover: none) and (pointer: coarse) { .auto { min-height: 44px; } }
</style>
