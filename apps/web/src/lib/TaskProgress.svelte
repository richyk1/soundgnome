<script lang="ts">
  // What an unfinished task is doing, or what it waits for.
  import { roll } from './motion';
  import { trackName } from './reasons';
  import { count, fraction, result, share } from './tasks';
  import type { TaskDto } from './types';

  interface Props {
    task: TaskDto;
    stopping: boolean;
    /** The task that has to finish first, by title. */
    waitsFor: string | null;
  }
  let { task, stopping, waitsFor }: Props = $props();

  const done = $derived(share(task));
  const doing = $derived.by(() => {
    if (stopping || task.status === 'Cancelling') return 'Stopping after this track';
    const ai = task.stats?.ai_curation;
    if (ai) return `Tidying names with AI, ${count(ai.processed)} of ${count(ai.total)}`;
    if (task.stats?.current) return `Now: ${trackName(task.stats.current)}`;
    if (task.total == null) return 'Getting the list of tracks';
    return task.task_type.startsWith('Sync') ? 'Checking which tracks you already have' : 'Starting';
  });
</script>

{#if task.status === 'Pending'}
  <p class="doing">{waitsFor ? `Starts after ${waitsFor}` : 'Waiting for another task to finish'}</p>
{:else}
  <div class="live">
    {#if done != null}
      <div class="bar" role="progressbar" aria-label="Progress" aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(done * 100)}>
        <div class="fill" style="transform: scaleX({done})"></div>
      </div>
    {/if}
    <p class="figures">
      {#if task.total}<span class="part strong" use:roll={task.progress}>{fraction(task)}</span>{/if}{#each result(task) as part}<span class="part" class:error={part.tone === 'error'}>{part.text}</span>{/each}
    </p>
    <p class="doing"><i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i><span>{doing}</span></p>
  </div>
{/if}

<style>
  p { margin: 0; }
  .live { display: flex; flex-direction: column; gap: 8px; }
  .bar { height: 6px; overflow: hidden; background: var(--surface-2); }
  .fill { width: 100%; height: 100%; background: var(--live); transform-origin: left; transition: transform var(--motion-normal) var(--ease-out); }
  .figures { font-size: 14px; line-height: 1.45; font-variant-numeric: tabular-nums; color: var(--muted); }
  .figures:empty { display: none; }
  .strong { display: inline-block; color: var(--text-bright); }
  .part + .part::before { content: '·'; margin: 0 6px; color: var(--muted); }
  .error { color: var(--error); }
  .doing { display: flex; align-items: center; gap: 8px; min-width: 0; font-size: 14px; line-height: 1.45; color: var(--muted); }
  .doing span { min-width: 0; overflow-wrap: anywhere; }
  .doing .pxi { flex: none; font-size: 16px; }
  @media (prefers-reduced-motion: reduce) { .fill { transition: none; } }
</style>
