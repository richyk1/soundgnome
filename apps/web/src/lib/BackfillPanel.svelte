<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { slide } from 'svelte/transition';
  import { getTasks } from './api';
  import type { TaskDto, TaskType } from './types';
  import StatefulButton from './StatefulButton.svelte';
  import { collapse, duration, roll } from './motion';
  import { formatFull, formatWhen, parseServerTime } from './server-time';

  interface Props {
    /** Page heading, e.g. "Fingerprint library". */
    title: string;
    /** What the pass does for the person, in a sentence or two. */
    description: string;
    /** Task type this panel tracks. */
    taskType: TaskType;
    /** What is happening while it runs, e.g. "Embedding artwork". */
    activeLabel: string;
    /** Verb for successful items, e.g. "fingerprinted" / "embedded". */
    okLabel: string;
    /** Short explanation of what "skipped" means for this pass. */
    skipHint?: string;
    /** Kick off the pass; resolves with the tracking task id. */
    start: () => Promise<{ task_id: number }>;
  }

  let { title, description, taskType, activeLabel, okLabel, skipHint, start }: Props = $props();

  let task = $state<TaskDto | null>(null);
  let errorMsg = $state<string | null>(null);
  let pollTimer: number | null = null;

  // The server fails whatever a previous run left behind with exactly this error.
  const stopped = $derived(task?.status === 'Failed' && (task.error?.startsWith('Interrupted by a server restart') ?? false));
  const active = $derived(task?.status === 'Pending' || task?.status === 'Running');
  const fill = $derived(task && task.total ? Math.min(1, task.progress / task.total) : 0);
  const pct = $derived(Math.round(fill * 100));

  const count = (n: number) => n.toLocaleString();
  const ranTo = (t: TaskDto) => (t.total ? `${count(t.progress)} of ${count(t.total)} tracks` : null);
  const lastRun = $derived(parseServerTime(task?.updated_at));

  type Part = { text: string; tone?: 'error' };
  const outcome = $derived.by<Part[]>(() => {
    if (!task) return [];
    if (task.status === 'Failed') {
      const at = ranTo(task);
      return [
        stopped
          ? { text: 'Stopped before finishing' }
          : { text: "Couldn't finish", tone: 'error' as const },
        ...(at ? [{ text: `Got through ${at}` }] : []),
      ];
    }
    if (task.status === 'Cancelled') {
      const at = ranTo(task);
      return [{ text: at ? `Cancelled at ${at}` : 'Cancelled' }];
    }
    const b = task.stats?.backfill;
    if (!b) return [{ text: 'Finished' }];
    return [
      { text: `${count(b.ok)} ${okLabel}` },
      ...(b.skipped > 0 ? [{ text: `${count(b.skipped)} skipped` }] : []),
      ...(b.errors > 0 ? [{ text: `${count(b.errors)} failed`, tone: 'error' as const }] : []),
    ];
  });

  async function refresh() {
    try {
      const tasks = await getTasks();
      const mine = tasks.filter((t) => t.task_type === taskType);
      task = mine.length ? mine.reduce((a, b) => (b.id > a.id ? b : a)) : null;
    } catch {
      /* transient poll failure: keep showing the last known state */
    }
  }

  async function run() {
    await start();
    await refresh();
  }

  onMount(() => {
    refresh();
    pollTimer = setInterval(refresh, 2000);
  });
  onDestroy(() => {
    if (pollTimer !== null) clearInterval(pollTimer);
  });
</script>

<section class="backfill">
  <header class="bf-head">
    <h2>{title}</h2>
    <StatefulButton
      label={task && !active ? 'Run again' : 'Run'}
      variant="primary"
      action={run}
      disabled={active}
      onError={(message) => (errorMsg = message)}
    />
  </header>

  <p class="bf-desc">{description}</p>

  {#if errorMsg}
    <div class="callout callout-error" role="alert">
      <i class="pxi pxi-square-alert" aria-hidden="true"></i>
      <div class="callout-body"><strong>Couldn't start.</strong><span>{errorMsg}</span></div>
    </div>
  {/if}

  {#if task && active}
    <div class="bf-live" out:collapse>
      {#if task.total}
        <div class="bf-track" role="progressbar" aria-label={activeLabel} aria-valuenow={pct} aria-valuemin="0" aria-valuemax="100">
          <div class="bf-fill" style="transform: scaleX({fill})"></div>
        </div>
      {/if}
      <div class="bf-line">
        {#if task.status === 'Pending'}
          <span>Waiting to start</span>
        {:else if task.total}
          <span>{activeLabel}: <span class="num" use:roll={task.progress}>{count(task.progress)}</span> of {count(task.total)} tracks</span>
          <span class="bf-pct" use:roll={pct}>{pct}%</span>
        {:else}
          <span>{activeLabel}…</span>
        {/if}
      </div>
    </div>
  {:else}
    <div class="bf-rows" in:slide={{ duration: duration(200) }}>
      <div class="bf-row">
        <span class="bf-label">Last run</span>
        <span class="bf-value" title={lastRun ? formatFull(lastRun) : undefined}>
          {task && lastRun ? formatWhen(lastRun) : 'Never'}
        </span>
      </div>
      {#if task}
        <div class="bf-row">
          <span class="bf-label">Result</span>
          <span class="bf-value">
            {#each outcome as part, i}<span class="part" class:error-text={part.tone === 'error'} class:warning-text={stopped && i === 0}>{part.text}</span>{/each}
          </span>
        </div>
        {#if skipHint && !stopped && task.status === 'Completed' && (task.stats?.backfill?.skipped ?? 0) > 0}
          <p class="bf-hint">{skipHint}</p>
        {/if}
      {/if}
    </div>
  {/if}
</section>

<style>
  .backfill {
    display: flex;
    flex-direction: column;
    gap: 16px;
    max-width: 720px;
  }
  .bf-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }
  .bf-head h2 {
    margin: 0;
    font-size: 16px;
    font-weight: 600;
    line-height: 1.35;
  }
  .bf-desc {
    margin: 0;
    max-width: 64ch;
    font-size: 14px;
    line-height: 1.5;
    color: var(--muted);
  }

  /* Running: a real bar and the count it is based on. */
  .bf-live {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .bf-track {
    height: 6px;
    overflow: hidden;
    background: var(--surface-2);
  }
  .bf-fill {
    width: 100%;
    height: 100%;
    background: var(--live);
    transform-origin: left;
    transition: transform var(--motion-normal) var(--ease-out);
  }
  .bf-line {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    font-size: 14px;
    font-variant-numeric: tabular-nums;
    color: var(--text);
  }
  .bf-pct { display: inline-block; color: var(--muted); }
  .num { display: inline-block; }

  /* Not running: last run and its result, as label and value rows. */
  .bf-rows {
    display: flex;
    flex-direction: column;
    border-top: 1px solid var(--border);
  }
  .bf-row {
    display: grid;
    grid-template-columns: 12rem minmax(0, 1fr);
    align-items: baseline;
    gap: 4px 24px;
    min-height: 48px;
    padding: 12px 0;
    border-bottom: 1px solid var(--border-soft);
    font-size: 14px;
  }
  .bf-label { color: var(--text); }
  .bf-value {
    min-width: 0;
    font-variant-numeric: tabular-nums;
    color: var(--text);
    overflow-wrap: anywhere;
  }
  .part + .part::before {
    content: '·';
    margin: 0 6px;
  }
  .error-text { color: var(--error); }
  .warning-text { color: var(--warning); }
  .bf-hint {
    margin: 0;
    padding-top: 12px;
    font-size: 13px;
    line-height: 1.45;
    color: var(--muted-2);
  }

  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .bf-head { flex-wrap: wrap; }
    .bf-desc, .bf-head h2 { overflow-wrap: anywhere; }
    .bf-row { grid-template-columns: 1fr; gap: 2px; }
  }
</style>
