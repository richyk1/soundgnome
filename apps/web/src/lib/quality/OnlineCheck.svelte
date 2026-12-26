<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { flip } from 'svelte/animate';
  import {
    applyRemoteAuditName,
    deleteAuditedReference,
    dismissRemoteAuditResult,
    getRemoteReferenceAudit,
    getTasks,
    startRemoteReferenceAudit,
  } from '../api';
  import { collapse, duration, roll } from '../motion';
  import type { ReferenceAuditViewDto, TaskDto } from '../types';
  import { platformLabel } from '../library/platform';
  import ConfirmBar from './ConfirmBar.svelte';
  import { when } from './format';
  import LinkModes, { type LinkMode } from './LinkModes.svelte';
  import Skeleton from './Skeleton.svelte';

  let { active, mode, onmode }: { active: boolean; mode: LinkMode; onmode: (next: LinkMode) => void } = $props();

  type Status = ReferenceAuditViewDto['status'];
  type StatusFilter = Status | 'all';

  const statusLabels: Record<Status, string> = {
    mismatch: 'Names differ',
    unreachable: 'Couldn’t reach',
    unsupported: 'Not checkable',
    missing: 'No online name',
    ok: 'Match',
    dismissed: 'Dismissed',
  };
  const statusOrder: Status[] = ['mismatch', 'unreachable', 'unsupported', 'missing', 'ok', 'dismissed'];
  const entityLabels = { artist: 'Artist', album: 'Album', track: 'Track' } as const;

  let results: ReferenceAuditViewDto[] = $state([]);
  let loading = $state(false);
  let starting = $state(false);
  let error: string | null = $state(null);
  let statusFilter: StatusFilter = $state('mismatch');
  let search = $state('');
  let platformFilter = $state('all');
  let entityFilter: 'all' | 'artist' | 'album' | 'track' = $state('all');
  let pending: { id: number; kind: 'apply' | 'remove' } | null = $state(null);
  let busyId: number | null = $state(null);

  // The running check, polled so progress is the server's real count.
  let taskId: number | null = $state(null);
  let task = $state<TaskDto | null>(null);
  let pollTimer: ReturnType<typeof setTimeout> | undefined;
  let destroyed = false;

  async function loadResults(quiet = false) {
    if (!quiet) loading = true;
    error = null;
    try {
      results = await getRemoteReferenceAudit();
    } catch {
      error = 'Couldn’t load the results.';
    } finally {
      loading = false;
    }
  }

  // Reload each time the person comes back to this view.
  $effect(() => {
    if (active) untrack(() => void loadResults());
  });

  const isRunning = (t: TaskDto) => t.status === 'Pending' || t.status === 'Running' || t.status === 'Cancelling';

  async function pollTask(id: number) {
    try {
      const found = (await getTasks()).find(t => t.id === id) ?? null;
      if (destroyed) return;
      task = found;
      if (found && isRunning(found)) {
        pollTimer = setTimeout(() => void pollTask(id), 2000);
        return;
      }
      taskId = null;
      task = null;
      await loadResults(true);
      if (found?.status === 'Failed') error = 'The online check stopped before it finished.';
    } catch {
      if (destroyed) return;
      taskId = null;
      task = null;
      error = 'Couldn’t follow the online check.';
    }
  }

  async function runCheck() {
    starting = true;
    error = null;
    try {
      const started = await startRemoteReferenceAudit();
      taskId = started.task_id;
      await loadResults(true);
      void pollTask(started.task_id);
    } catch {
      error = 'Couldn’t start the online check.';
    } finally {
      starting = false;
    }
  }

  onDestroy(() => {
    destroyed = true;
    clearTimeout(pollTimer);
  });

  async function act(result: ReferenceAuditViewDto, run: () => Promise<void>) {
    busyId = result.id;
    error = null;
    try {
      await run();
      pending = null;
      await loadResults(true);
    } catch {
      error = 'Couldn’t save that.';
    } finally {
      busyId = null;
    }
  }

  const applyName = (result: ReferenceAuditViewDto) => act(result, () => applyRemoteAuditName(result.id));
  const dismiss = (result: ReferenceAuditViewDto) => act(result, () => dismissRemoteAuditResult(result.id));
  const removeLink = (result: ReferenceAuditViewDto) => act(result, () => deleteAuditedReference(result.id));

  let counts = $derived.by(() => {
    const result: Partial<Record<Status, number>> = {};
    for (const item of results) result[item.status] = (result[item.status] ?? 0) + 1;
    return result;
  });
  let platforms = $derived([...new Set(results.map(r => r.platform).filter((p): p is string => p != null))].sort());
  let filtered = $derived(search.trim() !== '' || platformFilter !== 'all' || entityFilter !== 'all');
  let visible = $derived.by(() => {
    const needle = search.trim().toLowerCase();
    return results
      .filter(r => statusFilter === 'all' || r.status === statusFilter)
      .filter(r => platformFilter === 'all' || r.platform === platformFilter)
      .filter(r => entityFilter === 'all' || r.entity_type === entityFilter)
      .filter(r => !needle || [r.local_name, r.remote_name, r.external_id, r.external_url]
        .some(value => value?.toLowerCase().includes(needle)))
      .sort((a, b) => {
        const scoreA = a.similarity_score ?? Number.POSITIVE_INFINITY;
        const scoreB = b.similarity_score ?? Number.POSITIVE_INFINITY;
        return scoreA - scoreB || a.local_name.localeCompare(b.local_name);
      });
  });
  let progress = $derived(task?.total ? Math.min(1, task.progress / task.total) : 0);

  function confirmFor(result: ReferenceAuditViewDto) {
    if (pending?.kind === 'apply') {
      return { message: `Rename “${result.local_name}” to “${result.remote_name}”?`, label: 'Rename', danger: false };
    }
    return {
      message: `Remove the ${result.platform ? platformLabel(result.platform) : 'unknown'} link from “${result.local_name}”? This can't be undone.`,
      label: 'Remove link',
      danger: true,
    };
  }
</script>

<div class="toolbar">
  <LinkModes {mode} onselect={onmode} />
  <div class="toolbar-end">
    {#if results.length > 0}
      <button class="btn-secondary btn-sm" onclick={() => loadResults()} disabled={loading}>
        {#if loading}
          <i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Refreshing…
        {:else}
          Refresh
        {/if}
      </button>
    {/if}
    <button class="btn-primary btn-sm" onclick={runCheck} disabled={starting || taskId != null}>
      {#if starting || taskId != null}
        <i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Checking…
      {:else}
        Check links online
      {/if}
    </button>
  </div>
</div>

{#if results.length > 0}
  <div class="toolbar">
    <div class="filter-group chips" role="group" aria-label="Result">
      {#each statusOrder as status (status)}
        <button class="filter-btn" class:active={statusFilter === status} aria-pressed={statusFilter === status} onclick={() => { statusFilter = status; }}>
          {statusLabels[status]}
          <span class="chip-count" class:attention={status === 'mismatch' && (counts.mismatch ?? 0) > 0}>{counts[status] ?? 0}</span>
        </button>
      {/each}
      <button class="filter-btn" class:active={statusFilter === 'all'} aria-pressed={statusFilter === 'all'} onclick={() => { statusFilter = 'all'; }}>
        All <span class="chip-count">{results.length}</span>
      </button>
    </div>
  </div>
{/if}

{#if taskId != null}
  <div class="progress" role="status">
    <p class="progress-text">
      {#if task?.status === 'Pending'}
        Waiting for other work to finish.
      {:else if task?.total != null}
        Checking links: <span class="num" use:roll={task.progress}>{task.progress}</span> of {task.total}
      {:else if task}
        Checked <span class="num" use:roll={task.progress}>{task.progress}</span> links so far
      {:else}
        Starting the check…
      {/if}
      <a href="#tasks/{taskId}">See it in Activity</a>
    </p>
    {#if task?.total != null}
      <div class="bar" aria-hidden="true"><div class="fill" style:transform="scaleX({progress})"></div></div>
    {/if}
  </div>
{/if}

{#if results.length > 0}
<div class="filters">
  <div class="search-field">
    <i class="pxi pxi-search field-icon" aria-hidden="true"></i>
    <input
      type="search"
      class="search search-input"
      placeholder="Search results"
      bind:value={search}
      autocomplete="off"
      spellcheck="false"
      aria-label="Search results"
    />
  </div>
  <select class="filter-select" bind:value={platformFilter} aria-label="Site">
    <option value="all">All sites</option>
    {#each platforms as platform}
      <option value={platform}>{platformLabel(platform)}</option>
    {/each}
  </select>
  <select class="filter-select" bind:value={entityFilter} aria-label="Type">
    <option value="all">All types</option>
    <option value="artist">Artists</option>
    <option value="album">Albums</option>
    <option value="track">Tracks</option>
  </select>
</div>
{/if}

{#if error}
  <div class="callout callout-error" role="alert">
    <i class="pxi pxi-square-alert" aria-hidden="true"></i>
    <div class="callout-body">
      <strong>{error}</strong>
      <span>Try again.</span>
    </div>
  </div>
{/if}

{#if loading && results.length === 0}
  <Skeleton rows={4} lines={2} />
{:else if results.length === 0 && !error}
  <div class="empty">
    <i class="pxi pxi-link" aria-hidden="true"></i>
    <p class="empty-title">No links checked yet</p>
    <p class="empty-hint">A check compares the name on each linked page with the one in your library. It sends a request to every linked site.</p>
  </div>
{:else if results.length > 0}
  {#if filtered && visible.length > 0}
    <p class="found">{visible.length} {visible.length === 1 ? 'result' : 'results'}</p>
  {/if}
  <ul class="results">
    {#each visible as result (result.id)}
      <li class="result" class:dismissed={result.status === 'dismissed'} animate:flip={{ duration: duration(220) }} out:collapse={{ ms: 200 }}>
        <div class="body">
          <dl class="names">
            <dt>Library</dt>
            <dd>{result.local_name}</dd>
            <dt>Online</dt>
            <dd class:differs={result.status === 'mismatch'}>{result.remote_name ?? 'No name found'}</dd>
          </dl>
          <p class="meta">
            <span>{entityLabels[result.entity_type]}{result.platform ? ` on ${platformLabel(result.platform)}` : ''}</span>
            {#if statusFilter === 'all'}
              <span class:attention={result.status === 'mismatch'}>{statusLabels[result.status]}</span>
            {/if}
            {#if result.similarity_score != null}<span>{Math.round(result.similarity_score * 100)}% alike</span>{/if}
            {#if when(result.checked_at, true)}<span>Checked {when(result.checked_at, true)}</span>{/if}
            {#if result.external_url}
              <a href={result.external_url} target="_blank" rel="noreferrer">
                Open page<i class="pxi pxi-external-link" aria-hidden="true"></i>
              </a>
            {/if}
          </p>
        </div>
        <div class="actions">
          {#if pending?.id === result.id}
            {@const confirm = confirmFor(result)}
            <ConfirmBar
              message={confirm.message}
              confirmLabel={confirm.label}
              danger={confirm.danger}
              busy={busyId === result.id}
              oncancel={() => { pending = null; }}
              onconfirm={() => (pending?.kind === 'apply' ? applyName(result) : removeLink(result))}
            />
          {:else}
            {#if result.status === 'mismatch' && result.remote_name}
              <button class="btn-secondary btn-sm" onclick={() => { pending = { id: result.id, kind: 'apply' }; }} disabled={busyId === result.id}>Use online name</button>
            {/if}
            {#if result.status !== 'dismissed'}
              <button class="btn-ghost btn-sm quiet" onclick={() => dismiss(result)} disabled={busyId === result.id}>Dismiss</button>
            {/if}
            {#if result.platform != null && result.ref_type != null}
              <button class="btn-ghost btn-sm quiet remove" onclick={() => { pending = { id: result.id, kind: 'remove' }; }} disabled={busyId === result.id}>Remove link</button>
            {/if}
          {/if}
        </div>
      </li>
    {:else}
      <li class="none">
        <p class="empty-title">No results</p>
        <p class="empty-hint">Nothing matches these filters.</p>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .toolbar-end {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-left: auto;
  }
  .chip-count {
    font-variant-numeric: tabular-nums;
    color: var(--muted-2);
  }
  .chip-count.attention,
  .meta .attention { color: var(--warning); }
  .num { display: inline-block; font-variant-numeric: tabular-nums; }

  .progress { margin-bottom: 16px; }
  .progress-text {
    margin: 0 0 8px;
    font-size: 14px;
    color: var(--text);
  }
  .bar {
    height: 3px;
    border-radius: 2px;
    background: var(--surface-2);
    overflow: hidden;
  }
  .fill {
    height: 100%;
    background: var(--live);
    transform-origin: left;
    transition: transform var(--motion-normal) var(--ease-out);
  }
  @media (prefers-reduced-motion: reduce) {
    .fill { transition: none; }
  }

  .filters {
    display: grid;
    grid-template-columns: minmax(220px, 1fr) 150px 210px;
    gap: 8px;
    margin-bottom: 8px;
  }
  .search-field {
    position: relative;
    min-width: 0;
  }
  .field-icon {
    position: absolute;
    top: 50%;
    left: 12px;
    margin-top: -8px;
    font-size: 16px;
    line-height: 1;
    color: var(--muted-2);
    pointer-events: none;
  }
  .search-field input.search-input[type] {
    width: 100%;
    max-width: none;
    padding-left: 36px;
  }
  .filter-select {
    min-width: 0;
    min-height: 36px;
    padding: 0 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius-control);
    background: var(--surface);
    color: var(--text);
    font-family: inherit;
    font-size: 13px;
  }
  @media (max-width: 640px) {
    .filters { grid-template-columns: 1fr 1fr; }
    .search-field { grid-column: 1 / -1; }
    .chips {
      flex: 1 1 100%;
      flex-wrap: nowrap;
      overflow-x: auto;
      scrollbar-width: none;
      margin-inline: calc(var(--space-page) * -1);
      padding-inline: var(--space-page);
    }
    .chips > :global(.filter-btn) { flex: none; }
  }
  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .search-field input.search,
    .filter-select { min-height: 44px; }
  }

  .found {
    margin: 8px 0 0;
    font-size: 13px;
    color: var(--muted-2);
  }
  .results {
    list-style: none;
    margin: 8px 0 0;
    padding: 0;
  }
  .result {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px 16px;
    padding: 14px 0;
    border-top: 1px solid var(--border-soft);
  }
  .result:first-child { border-top-color: var(--border); }
  .result.dismissed .names { opacity: 0.7; }
  .body {
    flex: 1 1 320px;
    min-width: 0;
  }
  .names {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: 2px 14px;
    margin: 0;
    font-size: 14px;
    line-height: 1.45;
  }
  .names dt { color: var(--muted-2); }
  .names dd {
    margin: 0;
    color: var(--text-bright);
    overflow-wrap: anywhere;
  }
  .names dd.differs { font-weight: 600; }
  .meta {
    display: flex;
    flex-wrap: wrap;
    gap: 0 14px;
    margin: 6px 0 0;
    font-size: 13px;
    color: var(--muted-2);
  }
  .meta a {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--accent);
    text-decoration: none;
  }
  .meta a:hover { text-decoration: underline; }
  .meta a .pxi { font-size: 14px; }
  .actions {
    white-space: normal;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    flex: 0 1 auto;
    margin-left: auto;
    min-width: 0;
  }
  .actions:has(:global(.confirm)) { flex: 1 1 100%; }
  .quiet {
    border-color: transparent;
    color: var(--muted);
  }
  .remove:hover:not(:disabled) { color: var(--error); }
  .none {
    padding: 32px 0;
    text-align: center;
  }
  .none p { margin: 0 auto; }
</style>
