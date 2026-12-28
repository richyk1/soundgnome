<script lang="ts">
  // Everything one task did, on its own page.
  import { onMount } from 'svelte';
  import { cancelTask, getTask, retryTask } from './api';
  import { plain, trackName } from './reasons';
  import { formatFull, parseServerTime } from './server-time';
  import StatefulButton from './StatefulButton.svelte';
  import TaskProgress from './TaskProgress.svelte';
  import { canRerun, count, isActive, isStopped, platformNote, reviewReason, summary, taskTitle } from './tasks';
  import type { TaskDto } from './types';

  let { id }: { id: number } = $props();

  let task: TaskDto | null = $state(null);
  let failed = $state(false);
  let stopping = $state(false);
  let problem: string | null = $state(null);
  let copied = $state(false);

  async function load() {
    try {
      task = await getTask(id);
      failed = false;
      if (!isActive(task)) stopping = false;
    } catch {
      failed = task == null;
    }
  }

  onMount(() => {
    void load();
    const timer = setInterval(() => { if ((!task || isActive(task)) && !document.hidden) void load(); }, 2500);
    return () => clearInterval(timer);
  });

  async function stop() {
    stopping = true;
    problem = null;
    try {
      await cancelTask(id);
      await load();
    } catch {
      stopping = false;
      problem = "Couldn't stop it. Try again.";
    }
  }

  async function again() {
    await retryTask(id);
    await load();
  }

  /** What a change did to the tracks it lists; its label starts with that. */
  const changed = (label: string | null) =>
    label?.startsWith('Merged') ? 'Merged' : label?.startsWith('Added') ? 'Added' : label?.startsWith('Better') ? 'Improved' : 'Deleted';

  interface Line { name: string; note?: string; url?: string | null; error?: boolean }
  const groups = $derived.by(() => {
    const s = task?.stats;
    if (!task || !s) return [];
    const change = task.task_type === 'LibraryChange';
    const lines = (list: typeof s.added_tracks, note?: (reason: string | null) => string | undefined): Line[] =>
      list.map((t) => ({ name: trackName(t.track), note: note?.(t.reason) })).reverse();
    return [
      { title: 'Failed', total: s.errors.length, lines: s.errors.map((e): Line => ({ name: trackName(e.track), note: plain(e.reason), url: e.provider_url, error: true })) },
      { title: 'To review', total: s.to_validate, lines: lines(s.to_validate_tracks, reviewReason) },
      { title: task.task_type === 'FindImages' ? 'Found' : 'Added', total: s.downloaded, lines: lines(s.added_tracks) },
      { title: change ? changed(task.label) : 'Removed', total: s.removed, lines: lines(s.removed_tracks) },
      { title: 'Already in your library', total: s.skipped, lines: lines(s.skipped_tracks, (r) => (r?.startsWith('Upgraded') ? 'Replaced with a better file' : undefined)) },
    ].filter((g) => g.lines.length > 0);
  });

  const at = (value: string | null) => {
    const date = parseServerTime(value);
    return date ? formatFull(date) : '';
  };

  async function copy() {
    if (!task) return;
    const lines = [`Task #${task.id} ${task.task_type} ${task.status}`, task.error, ...(task.stats?.errors ?? []).map((e) => `${e.track}: ${e.reason}`)];
    try {
      await navigator.clipboard.writeText(lines.filter(Boolean).join('\n'));
      copied = true;
    } catch {
      problem = "Your browser didn't allow copying.";
    }
  }
  const hasErrors = $derived.by(() => !!task?.error || (task?.stats?.errors.length ?? 0) > 0);
</script>

<a class="back" href="#tasks"><i class="pxi pxi-arrow-left" aria-hidden="true"></i>Activity</a>

{#if failed}
  <div class="callout callout-error" role="alert">
    <i class="pxi pxi-square-alert" aria-hidden="true"></i>
    <div class="callout-body"><strong>Couldn't load this.</strong><span>It may be gone, or the server didn't answer.</span></div>
    <button class="btn-secondary btn-sm" onclick={load}>Try again</button>
  </div>
{:else if task}
  {@const platform = platformNote(task)}
  <header>
    <div>
      <h1>{taskTitle(task)}</h1>
      {#if platform}<p class="muted">{platform}</p>{/if}
    </div>
    {#if isActive(task)}
      <button class="btn-secondary" disabled={stopping} onclick={stop}>{stopping ? 'Stopping' : 'Stop'}</button>
    {:else if canRerun(task)}
      <StatefulButton label={task.status === 'Completed' ? 'Run again' : 'Try again'} variant="ghost" action={again} onError={(m) => (problem = m && "Couldn't start it. Try again.")} />
    {/if}
  </header>
  {#if problem}<p class="error" role="alert">{problem}</p>{/if}

  {#if isActive(task)}
    <TaskProgress {task} {stopping} waitsFor={null} />
  {:else}
    {#if isStopped(task)}
      <p class="lead">Stopped when the server restarted.</p>
    {:else if task.error}
      <p class="lead error">{plain(task.error)}</p>
    {/if}
    {#if !(task.status === 'Failed' && summary(task).length === 1)}<p class="lead">{#each summary(task) as part}<span class="part" class:error={part.tone === 'error'}>{part.text}</span>{/each}</p>{/if}
  {/if}

  <p class="muted">
    {isActive(task) ? 'Added' : 'Started'} {at(task.created_at)}{#if !isActive(task)}, {task.status === 'Completed' ? 'finished' : 'ended'} {at(task.updated_at)}{/if}
  </p>

  {#if (task.stats?.to_validate ?? 0) > 0 || task.task_type === 'ReferenceAudit' || hasErrors}
    <div class="actions">
      {#if (task.stats?.to_validate ?? 0) > 0}<a class="btn-secondary btn-sm" href="#data-quality">Sort them</a>{/if}
      {#if task.task_type === 'ReferenceAudit' && !isActive(task)}<a class="btn-secondary btn-sm" href="#data-quality">Go through them</a>{/if}
      {#if hasErrors}<button class="btn-secondary btn-sm" onclick={copy}>{copied ? 'Copied' : 'Copy error details'}</button>{/if}
    </div>
  {/if}

  {#each groups as group (group.title)}
    <section>
      <h2>{group.title} <span class="n">{count(group.total)}</span></h2>
      <ul>
        {#each group.lines as line, i (i)}
          <li>
            {#if line.url}<a class="name" href={line.url} target="_blank" rel="noopener noreferrer">{line.name}</a>{:else}<span class="name">{line.name}</span>{/if}
            {#if line.note}<span class="note" class:error={line.error}>{line.note}</span>{/if}
          </li>
        {/each}
      </ul>
    </section>
  {/each}
{:else}
  <div class="sk sk-line" aria-hidden="true"></div>
{/if}

<style>
  .back { display: inline-flex; align-items: center; align-self: flex-start; gap: 6px; min-height: 32px; font-size: 14px; color: var(--muted); text-decoration: none; }
  .back:hover { color: var(--text-bright); }
  .back .pxi { font-size: 16px; }
  header { display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; }
  h1 { margin: 0; font-size: 28px; line-height: 1.15; overflow-wrap: anywhere; }
  p { margin: 0; }
  .muted { font-size: 13px; line-height: 1.45; color: var(--muted); }
  header .muted { margin-top: 4px; font-size: 14px; }
  .lead { font-size: 15px; line-height: 1.45; font-variant-numeric: tabular-nums; color: var(--text); }
  .error { color: var(--error); }
  .part + .part::before { content: '·'; margin: 0 6px; color: var(--muted); }
  .actions { display: flex; flex-wrap: wrap; gap: 8px; }
  .actions a { display: inline-flex; align-items: center; text-decoration: none; }
  section { margin-top: 12px; }
  h2 { margin: 0 0 6px; font-size: 16px; font-weight: 600; color: var(--text-bright); }
  .n { margin-left: 4px; font-weight: 400; font-variant-numeric: tabular-nums; color: var(--muted); }
  ul { margin: 0; padding: 0; list-style: none; border-top: 1px solid var(--border); }
  /* Thousands of rows: the ones out of view are not laid out. */
  li { display: flex; align-items: baseline; justify-content: space-between; gap: 4px 16px; padding: 9px 0; border-bottom: 1px solid var(--border-soft); font-size: 14px; line-height: 1.45; content-visibility: auto; contain-intrinsic-size: auto 38px; }
  .name { min-width: 0; color: var(--text); overflow-wrap: anywhere; }
  a.name { text-decoration: underline; text-decoration-color: var(--border); text-underline-offset: 3px; }
  a.name:hover { text-decoration-color: currentColor; }
  .note { flex: none; max-width: 50%; font-size: 13px; text-align: right; color: var(--muted); }
  .note.error { color: var(--error); }
  .sk-line { width: 45%; height: 28px; }
  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .back { min-height: 44px; }
    h1 { font-size: 24px; }
    .actions :is(a, button), header :global(button) { min-height: 44px; }
    li { flex-direction: column; }
    .note { max-width: none; text-align: left; }
  }
</style>
