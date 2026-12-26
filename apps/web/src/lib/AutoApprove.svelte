<script lang="ts">
  import { onMount } from 'svelte';
  import { getAutoApprove, setAutoApprove } from './api';
  import { failure } from './reasons';
  import AutoLimit from './sort/AutoLimit.svelte';

  let from: number | null = $state(null);
  let ready = $state(false);
  let busy = $state(false);
  let error: string | null = $state(null);
  let started: { count: number; taskId: number } | null = $state(null);

  onMount(async () => {
    try {
      from = (await getAutoApprove()).from;
      ready = true;
    } catch (e: unknown) {
      error = failure('load auto approve', e);
    }
  });

  async function save(next: number | null) {
    const before = from;
    from = next;
    busy = true;
    error = null;
    started = null;
    try {
      const { task_id, track_ids } = await setAutoApprove(next);
      if (task_id !== null) started = { count: track_ids.length, taskId: task_id };
    } catch (e: unknown) {
      from = before;
      error = failure('save auto approve', e);
    } finally {
      busy = false;
    }
  }
</script>

<section>
  <label>
    <span class="name">Auto approve matches</span>
    <input type="checkbox" role="switch" class="switch" checked={from !== null} disabled={!ready || busy} onchange={(e) => save(e.currentTarget.checked ? 0.9 : null)} />
  </label>
  <p class="about">Tracks that need a check are added to your library with their match when it is certain enough. Turning it off doesn't undo what was added.</p>
  {#if from !== null}<AutoLimit value={from} onchange={(next) => save(next)} />{/if}
  {#if error}<p class="error" role="alert">{error}</p>
  {:else if started}<p role="status">Adding {started.count.toLocaleString()}. <a href="#tasks/{started.taskId}">See it in Activity</a></p>{/if}
</section>

<style>
  section { max-width: 720px; margin-bottom: 32px; padding-bottom: 24px; border-bottom: 1px solid var(--border-soft); }
  label { display: flex; align-items: center; justify-content: space-between; gap: 16px; min-height: 44px; cursor: pointer; }
  .name { font-size: 16px; font-weight: 600; color: var(--text-bright); }
  p { margin: 8px 0 0; max-width: 64ch; font-size: 14px; line-height: 1.45; color: var(--muted); }
  .about { margin: 0 0 12px; }
  .error { color: var(--error); }
  a { color: var(--accent); }
</style>
