<script lang="ts">
  // Everything the app is doing, has queued and has done. Nothing folds: what
  // matters is on the line, and a line opens the task's own page.
  import { onMount } from 'svelte';
  import { flip } from 'svelte/animate';
  import { cancelTask, getLookupProgress, getTasks, retryTask } from '../lib/api';
  import { collapse, duration } from '../lib/motion';
  import { plain, trackName } from '../lib/reasons';
  import { formatWhen, parseServerTime } from '../lib/server-time';
  import StatefulButton from '../lib/StatefulButton.svelte';
  import TaskPage from '../lib/TaskPage.svelte';
  import TaskProgress from '../lib/TaskProgress.svelte';
  import { count, fraction, isActive, isStopped, latest, platformNote, summary, taskTitle } from '../lib/tasks';
  import type { LookupProgressDto, TaskDto } from '../lib/types';

  /** The task whose page is open. */
  let { openId }: { openId: number | null } = $props();

  let tasks: TaskDto[] = $state([]);
  let lookup: LookupProgressDto | null = $state(null);
  let loading = $state(true);
  let loadFailed = $state(false);
  let stopping: Set<number> = $state(new Set());
  let problems: Record<number, string> = $state({});
  let shownDays = $state(7);

  async function refresh() {
    try {
      tasks = await getTasks();
      loadFailed = false;
      if (stopping.size > 0) {
        const active = new Set(tasks.filter(isActive).map((t) => t.id));
        stopping = new Set([...stopping].filter((id) => active.has(id)));
      }
    } catch {
      // A failed poll keeps what is on screen; only an empty first load says so.
      if (loading) loadFailed = true;
    } finally {
      loading = false;
    }
  }

  async function refreshLookup() {
    try {
      lookup = await getLookupProgress();
    } catch {
      // The next round will do.
    }
  }

  onMount(() => {
    void refresh();
    void refreshLookup();
    const every = (ms: number, run: () => void) => setInterval(() => { if (!document.hidden && openId == null) run(); }, ms);
    const timers = [every(2500, refresh), every(10_000, refreshLookup)];
    return () => timers.forEach(clearInterval);
  });

  // Coming back from a task's page.
  $effect(() => { if (openId == null) void refresh(); });

  function setProblem(id: number, message: string | null) {
    const { [id]: _, ...rest } = problems;
    problems = message ? { ...rest, [id]: message } : rest;
  }

  async function stop(task: TaskDto) {
    stopping = new Set([...stopping, task.id]);
    setProblem(task.id, null);
    try {
      await cancelTask(task.id);
    } catch {
      setProblem(task.id, "Couldn't stop it. Try again.");
      stopping = new Set([...stopping].filter((id) => id !== task.id));
    }
    await refresh();
  }

  async function retry(task: TaskDto) {
    await retryTask(task.id);
    await refresh();
  }

  const running = $derived(tasks.filter((t) => t.status === 'Running' || t.status === 'Cancelling'));
  // The queue runs in the order things were added; one tried again joins the end.
  const waiting = $derived(
    tasks
      .filter((t) => t.status === 'Pending')
      .sort((a, b) => (a.updated_at ?? '').localeCompare(b.updated_at ?? '') || a.id - b.id),
  );
  // One that was started again since is history, whatever became of it.
  const attention = $derived.by(() => {
    const seen = new Set<string>();
    return tasks.filter((t) => {
      const key = `${taskTitle(t)}:${platformNote(t)}`;
      const newest = !seen.has(key);
      seen.add(key);
      return newest && t.status === 'Failed';
    });
  });
  const before = (i: number) => {
    const first = i === 0 ? running[0] : waiting[i - 1];
    return first ? taskTitle(first) : null;
  };

  const when = (iso: string | null) => {
    const date = parseServerTime(iso);
    return date ? formatWhen(date) : '';
  };
  const clock = (iso: string | null) =>
    parseServerTime(iso)?.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' }) ?? '';

  function dayName(date: Date): string {
    const start = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
    const ago = Math.round((start(new Date()) - start(date)) / 86_400_000);
    if (ago === 0) return 'Today';
    if (ago === 1) return 'Yesterday';
    return date.toLocaleDateString([], { weekday: ago < 7 ? 'long' : undefined, month: 'long', day: 'numeric', year: date.getFullYear() === new Date().getFullYear() ? undefined : 'numeric' });
  }

  const days = $derived.by(() => {
    const finished = tasks
      .filter((t) => !isActive(t) && !attention.includes(t))
      .sort((a, b) => (b.updated_at ?? '').localeCompare(a.updated_at ?? ''));
    const list: { name: string; tasks: TaskDto[] }[] = [];
    for (const task of finished) {
      const date = parseServerTime(task.updated_at);
      const name = date ? dayName(date) : 'Earlier';
      if (list.at(-1)?.name !== name) list.push({ name, tasks: [] });
      list.at(-1)!.tasks.push(task);
    }
    return list;
  });

  /** One line about what went into a task, most useful first. */
  function detail(task: TaskDto): { text: string; error?: boolean } | null {
    const errors = task.stats?.errors ?? [];
    if (errors.length > 0) {
      const more = errors.length > 1 ? ` And ${count(errors.length - 1)} more.` : '';
      return { text: `Failed: ${trackName(errors[0].track)}. ${plain(errors[0].reason)}${more}`, error: true };
    }
    const names = latest(task);
    return names ? { text: names } : null;
  }
</script>

{#snippet heading(task: TaskDto)}
  {@const platform = platformNote(task)}
  <a class="title" href="#tasks/{task.id}">{taskTitle(task)}{#if platform}<span class="platform">{platform}</span>{/if}</a>
{/snippet}

{#snippet stopButton(task: TaskDto)}
  <button class="btn-secondary btn-sm" disabled={stopping.has(task.id)} onclick={() => stop(task)} aria-label="Stop: {taskTitle(task)}">
    {stopping.has(task.id) ? 'Stopping' : 'Stop'}
  </button>
{/snippet}

{#snippet problem(task: TaskDto)}
  {#if problems[task.id]}<p class="error" role="alert">{problems[task.id]}</p>{/if}
{/snippet}

<div class="tasks-page">
  {#if openId != null}
    {#key openId}<TaskPage id={openId} />{/key}
  {:else}
    <h1>Activity</h1>

    {#if loading}
      <ul aria-hidden="true">
        {#each [0, 1, 2, 3] as i (i)}<li><div class="sk sk-line"></div></li>{/each}
      </ul>
    {:else if loadFailed}
      <div class="callout callout-error" role="alert">
        <i class="pxi pxi-square-alert" aria-hidden="true"></i>
        <div class="callout-body">
          <strong>Couldn't load activity.</strong>
          <span>Check that the server is running, then try again.</span>
        </div>
        <button class="btn-secondary btn-sm" onclick={refresh}>Try again</button>
      </div>
    {:else}
      <section>
        <h2>Now</h2>
        <ul>
          {#each running as task (task.id)}
            <li class="roomy" out:collapse>
              <div class="head">{@render heading(task)}{@render stopButton(task)}</div>
              <TaskProgress {task} stopping={stopping.has(task.id)} waitsFor={null} />
              {@render problem(task)}
            </li>
          {:else}
            {#if !lookup || lookup.state === 'done'}<li class="quiet">Nothing is running.</li>{/if}
          {/each}
          {#if lookup && lookup.state !== 'done'}
            <li class="roomy">
              <div class="head"><span class="title">Find matches for Review</span></div>
              <div class="bar" role="progressbar" aria-label="Progress" aria-valuemin="0" aria-valuemax={lookup.total} aria-valuenow={lookup.checked}>
                <div class="fill" class:idle={lookup.state !== 'working'} style="transform: scaleX({lookup.checked / lookup.total})"></div>
              </div>
              <p class="line"><span class="strong">{count(lookup.checked)} of {count(lookup.total)} tracks</span></p>
              <p class="line">
                {#if lookup.state === 'waiting'}
                  Paused while other work runs
                {:else if lookup.state === 'paused'}
                  The music databases aren't answering. It tries again in a few minutes.
                {:else}
                  <i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>{lookup.current ? `Now: ${trackName(lookup.current)}` : 'Working through your tracks'}
                {/if}
              </p>
            </li>
          {/if}
        </ul>
      </section>

      {#if waiting.length > 0}
        <section>
          <h2>Up next <span class="n">{waiting.length}</span></h2>
          <ul>
            {#each waiting as task, i (task.id)}
              <li class="next" animate:flip={{ duration: duration(220) }} out:collapse>
                <div class="text">
                  {@render heading(task)}
                  <p class="line">{task.total ? `${count(task.total)} tracks. ` : ''}{before(i) ? `Starts after ${before(i)}` : 'Starting soon'}</p>
                  {@render problem(task)}
                </div>
                {@render stopButton(task)}
              </li>
            {/each}
          </ul>
        </section>
      {/if}

      {#if attention.length > 0}
        <section>
          <h2>Didn't finish <span class="n">{attention.length}</span></h2>
          <ul>
            {#each attention as task (task.id)}
              {@const at = task.progress > 0 ? fraction(task) : null}
              <li class="next" animate:flip={{ duration: duration(220) }} out:collapse>
                <div class="text">
                  {@render heading(task)}
                  <p class="line">
                    <span class:error={!isStopped(task)}>{isStopped(task) ? 'Stopped when the server restarted.' : plain(task.error ?? '')}</span>
                    {at ? `Got through ${at}, ` : ''}{when(task.updated_at)}
                  </p>
                  {@render problem(task)}
                </div>
                {#if task.can_retry}
                  <StatefulButton label="Try again" variant="ghost" size="sm" action={() => retry(task)} onError={(m) => setProblem(task.id, m && "Couldn't start it. Try again.")} />
                {/if}
              </li>
            {/each}
          </ul>
        </section>
      {/if}

      {#each days.slice(0, shownDays) as day (day.name)}
        <section>
          <h2>{day.name}</h2>
          <ul>
            {#each day.tasks as task (task.id)}
              {@const info = detail(task)}
              <li class="done">
                <div class="text">
                  {@render heading(task)}
                  {#if info}<p class="line names" class:error={info.error}>{info.text}</p>{/if}
                </div>
                <p class="line outcome">{#each summary(task) as part}<span class="part" class:error={part.tone === 'error'}>{part.text}</span>{/each}</p>
                <time class="line" datetime={parseServerTime(task.updated_at)?.toISOString()}>{clock(task.updated_at)}</time>
              </li>
            {/each}
          </ul>
        </section>
      {/each}
      {#if days.length > shownDays}
        <button class="btn-secondary more" onclick={() => (shownDays += 14)}>Show older</button>
      {/if}
    {/if}
  {/if}
</div>

<style>
  .tasks-page { display: flex; flex-direction: column; gap: 16px; width: 100%; max-width: 960px; box-sizing: border-box; padding: var(--space-page); }
  h1 { margin: 0; font-size: 32px; line-height: 1.05; }
  section { margin-top: 12px; }
  h2 { margin: 0 0 4px; font-size: 16px; font-weight: 600; line-height: 1.35; color: var(--text-bright); }
  .n { margin-left: 4px; font-weight: 400; font-variant-numeric: tabular-nums; color: var(--muted); }
  ul { margin: 0; padding: 0; list-style: none; border-top: 1px solid var(--border); }
  li { border-bottom: 1px solid var(--border-soft); }
  p { margin: 0; }

  .title { min-width: 0; font-size: 14px; font-weight: 500; line-height: 1.4; color: var(--text-bright); text-decoration: none; overflow-wrap: anywhere; }
  a.title:hover { text-decoration: underline; text-underline-offset: 3px; }
  .platform { margin-left: 8px; font-size: 13px; font-weight: 400; color: var(--muted); }
  .line { font-size: 13px; line-height: 1.45; font-variant-numeric: tabular-nums; color: var(--muted); overflow-wrap: anywhere; }
  .error { font-size: 13px; color: var(--error); }

  .roomy { display: flex; flex-direction: column; gap: 10px; padding: 16px 0 18px; }
  .roomy .title { font-size: 16px; font-weight: 600; }
  .roomy .line { display: flex; align-items: center; gap: 8px; font-size: 14px; }
  .roomy .pxi { flex: none; font-size: 16px; }
  .strong { color: var(--text-bright); }
  .head { display: flex; align-items: center; justify-content: space-between; gap: 16px; }
  .bar { height: 6px; overflow: hidden; background: var(--surface-2); }
  .fill { width: 100%; height: 100%; background: var(--live); transform-origin: left; transition: transform var(--motion-normal) var(--ease-out); }
  .fill.idle { background: var(--muted-2); }
  .quiet { padding: 14px 0; font-size: 14px; color: var(--muted); }

  .next { display: flex; align-items: center; justify-content: space-between; gap: 16px; padding: 12px 0; }
  .text { min-width: 0; }

  /* The whole line opens the task's page. */
  .done { position: relative; display: grid; grid-template-columns: minmax(0, 1fr) auto 5rem; align-items: baseline; gap: 2px 20px; padding: 11px 0; }
  .done .title::after { content: ''; position: absolute; inset: 0; }
  .done:hover { background: color-mix(in srgb, var(--surface-2) 45%, transparent); }
  .names { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .outcome { text-align: right; }
  .part + .part::before { content: '·'; margin: 0 6px; color: var(--muted); }
  time { text-align: right; white-space: nowrap; }
  .more { align-self: flex-start; }
  .sk-line { width: 45%; height: 14px; margin: 15px 0; }
  .callout .btn-sm { flex-shrink: 0; margin-left: auto; }
  @media (prefers-reduced-motion: reduce) { .fill { transition: none; } }

  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    h1 { font-size: 28px; }
    .done { grid-template-columns: minmax(0, 1fr) auto; }
    .done .text { grid-column: 1; }
    .done time { grid-column: 2; grid-row: 1; }
    .outcome { grid-column: 1 / -1; text-align: left; }
    .names { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; white-space: normal; }
    li :global(button) { min-height: 44px; }
    .more { min-height: 44px; }
  }
</style>
