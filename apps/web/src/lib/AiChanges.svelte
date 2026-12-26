<script lang="ts">
  // Titles and artists AI rewrote, newest first.
  import { onMount } from 'svelte';
  import { getAiCleanupLog } from './api';
  import { formatWhen, parseServerTime } from './server-time';
  import type { AiCleanupLogDto } from './types';

  let log: AiCleanupLogDto[] | null = $state(null);
  let failed = $state(false);
  let shown = $state(8);

  onMount(async () => {
    try {
      log = await getAiCleanupLog();
    } catch {
      failed = true;
    }
  });
  const when = (raw: string | null) => {
    const at = parseServerTime(raw);
    return at ? formatWhen(at) : null;
  };
</script>

<section>
  <h2>What AI changed</h2>
  {#if failed}<p class="quiet">Couldn't load the changes.</p>
  {:else if log?.length === 0}<p class="quiet">No changes yet.</p>
  {:else if log}
    <ul>
      {#each log.slice(0, shown) as item (item.id)}
        {@const before = item.before_artists.join(', ')}
        {@const after = item.after_artists.join(', ')}
        <li>
          <p class="now">{item.after_title}{#if before !== after}{' by '}{after || 'no artist'}{/if}</p>
          <p class="quiet">Was: {item.before_title}{#if before !== after}{' by '}{before || 'no artist'}{/if}{#if when(item.created_at)}{' · '}{when(item.created_at)}{/if}</p>
        </li>
      {/each}
    </ul>
    {#if log.length > shown}<button type="button" class="btn-secondary btn-sm" onclick={() => (shown += 30)}>Show older</button>{/if}
  {/if}
</section>

<style>
  section { margin-top: 32px; }
  h2 { margin: 0 0 8px; font-size: 16px; font-weight: 600; color: var(--text-bright); }
  p { margin: 0; line-height: 1.45; overflow-wrap: anywhere; }
  .now { font-size: 14px; color: var(--text-bright); }
  .quiet { font-size: 13px; color: var(--muted); }
  ul { list-style: none; margin: 0 0 12px; padding: 0; }
  li { padding: 10px 0; border-top: 1px solid var(--border-soft); }
</style>
