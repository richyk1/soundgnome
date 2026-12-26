<script lang="ts">
  // The colours of a cover, blurred, behind whatever shows it. Fills its positioned
  // parent, which must be a stacking context; --glow-inset and --glow-width move the edges.
  import { fade } from 'svelte/transition';
  import { artwork } from './artwork';
  import { duration } from './motion';

  let { src }: { src: string | null } = $props();
</script>

<div class="glow" aria-hidden="true">
  {#key src}
    {#if src}
      <img
        src={artwork(src, 'small')}
        alt=""
        transition:fade={{ duration: duration(500) }}
        onerror={(e) => ((e.currentTarget as HTMLElement).hidden = true)}
      />
    {/if}
  {/key}
</div>

<style>
  .glow { position: absolute; z-index: -1; inset: var(--glow-inset, 0); width: var(--glow-width, auto); pointer-events: none; }
  img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    border-radius: 50%;
    filter: blur(64px) saturate(1.4);
    opacity: var(--ambient);
  }
</style>
