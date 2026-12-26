<script lang="ts">
  // A job to start by hand; its progress and result are in Activity.
  import { failure } from './reasons';

  interface Props {
    title: string;
    description: string;
    actions: { label: string; start: () => Promise<{ task_id: number }> }[];
  }
  let { title, description, actions }: Props = $props();

  let busy = $state(false);
  let taskId: number | null = $state(null);
  let error: string | null = $state(null);

  async function run(start: () => Promise<{ task_id: number }>) {
    busy = true;
    error = null;
    try {
      taskId = (await start()).task_id;
    } catch (e: unknown) {
      error = failure('start', e);
    } finally {
      busy = false;
    }
  }
</script>

<section>
  <h2>{title}</h2>
  <p>{description}</p>
  <div class="buttons">
    {#each actions as action (action.label)}
      <button type="button" class="btn-secondary" disabled={busy} onclick={() => run(action.start)}>{action.label}</button>
    {/each}
  </div>
  {#if error}<p class="error" role="alert">{error}</p>
  {:else if taskId !== null}<p role="status">Started. <a href="#tasks/{taskId}">See it in Activity</a></p>{/if}
</section>

<style>
  section { margin-top: 32px; padding-top: 24px; border-top: 1px solid var(--border-soft); }
  h2 { margin: 0 0 8px; font-size: 16px; font-weight: 600; color: var(--text-bright); }
  p { margin: 0; max-width: 64ch; font-size: 14px; line-height: 1.45; color: var(--muted); }
  .buttons { display: flex; flex-wrap: wrap; gap: 8px; margin: 12px 0; }
  .error { color: var(--error); }
  a { color: var(--accent); }
  @media (max-width: 860px), (hover: none) and (pointer: coarse) { button { min-height: 44px; } }
</style>
