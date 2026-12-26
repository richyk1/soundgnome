<script lang="ts">
  // The details of a playlist's sync: when it runs next, what the last one did,
  // and the buttons to start or stop one.
  import { cancelTask, downloadUrl, type PlaylistSyncDto } from '../api';
  import { plain, trackName } from '../reasons';
  import { isActive, whenText } from './playlistSync';

  interface Props {
    url: string;
    platform: string;
    sync: PlaylistSyncDto;
    /** Something was started or stopped. */
    onChange: () => Promise<void>;
  }
  let { url, platform, sync, onChange }: Props = $props();

  let busy = $state(false);
  /** The sync asked to stop. It finishes the track it is on first. */
  let stopping: number | null = $state(null);
  let failed: string | null = $state(null);

  const last = $derived(sync.last);
  const active = $derived(isActive(sync));
  const next = $derived(whenText(sync.next_run));

  const facts = $derived.by(() => {
    const list: [string, string][] = [];
    list.push([
      'Next sync',
      sync.schedule_id == null ? 'Only when you start it' : next || 'Automatic sync is turned off in Tools',
    ]);
    if (!last) return list;
    if (last.status === 'Running' && last.total) list.push(['Checked', `${last.progress.toLocaleString()} of ${last.total.toLocaleString()} tracks`]);
    if (last.status === 'Pending') return list;
    list.push(['Added', last.added.toLocaleString()]);
    list.push(['Waiting in Review', last.to_review.toLocaleString()]);
    list.push(['Already had', last.already_had.toLocaleString()]);
    if (last.failed > 0) list.push(['Failed', last.failed.toLocaleString()]);
    return list;
  });

  async function act(what: string, run: () => Promise<unknown>) {
    busy = true;
    failed = null;
    try {
      await run();
    } catch {
      failed = `Couldn't ${what} the sync. Try again.`;
    }
    await onChange();
    busy = false;
  }
</script>

<div class="details">
  {#if last?.status === 'Failed' && last.error}
    <p class="problem">{plain(last.error)}</p>
  {/if}
  <dl>
    {#each facts as [name, value] (name)}
      <div><dt>{name}</dt><dd>{value}</dd></div>
    {/each}
  </dl>
  {#if last && last.failures.length > 0}
    <details class="failed">
      <summary>Which ones failed</summary>
      <ul>
      {#each last.failures as f, i (i)}
        <li><span class="track">{trackName(f.track)}</span> {plain(f.reason)}</li>
      {/each}
      {#if last.failed > last.failures.length}<li>And {last.failed - last.failures.length} more, in Activity.</li>{/if}
      </ul>
    </details>
  {/if}
  <div class="actions">
    {#if active && last}
      <button class="btn-secondary btn-sm" disabled={busy || stopping === last.task_id} onclick={() => act('stop', async () => { await cancelTask(last.task_id); stopping = last.task_id; })}>{stopping === last.task_id ? 'Stopping' : 'Stop'}</button>
    {:else}
      <button class="btn-secondary btn-sm" disabled={busy} onclick={() => act('start', () => downloadUrl(url))}>Sync now</button>
    {/if}
    <a class="btn-secondary btn-sm" href={url} target="_blank" rel="noopener noreferrer">Open on {platform}<i class="pxi pxi-external-link" aria-hidden="true"></i></a>
  </div>
  {#if failed}<p class="problem" role="alert">{failed}</p>{/if}
</div>

<style>
  .details { display: flex; flex-direction: column; gap: 12px; }
  .problem { margin: 0; font-size: 13px; line-height: 1.45; color: var(--error); }
  dl { display: flex; flex-wrap: wrap; gap: 8px 28px; margin: 0; }
  dt { font-size: 12px; color: var(--muted); }
  dd { margin: 2px 0 0; font-size: 14px; font-variant-numeric: tabular-nums; color: var(--text-bright); }
  .failed { font-size: 13px; color: var(--muted); }
  summary { width: fit-content; font-weight: 500; cursor: pointer; }
  summary:hover { color: var(--text-bright); }
  ul { margin: 6px 0 0; padding: 0; list-style: none; line-height: 1.45; }
  li { padding: 4px 0; }
  .track { color: var(--text); font-weight: 500; }
  .actions { display: flex; flex-wrap: wrap; gap: 8px; }
  .actions a { display: inline-flex; align-items: center; gap: 6px; text-decoration: none; }
  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .actions :is(a, button) { min-height: 44px; }
    summary { padding: 12px 0; }
  }
</style>
