<script lang="ts">
  // Which liked songs and synced playlists a track is in.
  import PlatformMark from '../PlatformMark.svelte';
  import { labelsOf } from './labels.svelte';
  import { platformLabel } from './platform';

  let { trackId }: { trackId: number } = $props();
  const labels = $derived(labelsOf(trackId));
</script>

{#if labels.length > 0}
  <span class="labels">
    {#each labels as { id, name, source, liked } (id)}
      {@const text = liked ? 'Liked' : name}
      {@const where = liked ? `Liked on ${platformLabel(source)}` : `In your ${platformLabel(source)} playlist ${name}`}
      <span class="label" title={where} role="img" aria-label={where}>
        <span class="disc"><PlatformMark platform={source} size={12} /></span>
        <span class="text">{text}</span>
      </span>
    {/each}
  </span>
{/if}

<style>
  .labels { flex: 0 1 auto; display: flex; align-items: center; gap: 12px; min-width: 0; }
  .label { display: flex; align-items: center; gap: 6px; min-width: 0; font-size: 13px; color: var(--muted); }
  /* Always dark, like the tag on a cover, so every logo reads in any theme. */
  .disc { flex: none; display: grid; place-items: center; width: 20px; height: 20px; border-radius: 50%; background: #0a0a0a; }
  .text { max-width: 120px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .labels { flex: none; gap: 4px; }
    .text { display: none; }
  }
</style>
