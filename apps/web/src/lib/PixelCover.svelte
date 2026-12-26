<script lang="ts">
  import { pixelCover } from './pixel-art';
  import { theme } from './theme.svelte';
  import { loadFade } from './motion';
  import { artwork, isPlaceholder, type ArtSize } from './artwork';

  interface Props {
    /** Real artwork; the generated sprite stands in when it is missing or fails to load. */
    src?: string | null;
    /** Stable identity for the sprite, e.g. `album:42`, `track:7`, `artist:3`. */
    seed: string;
    alt?: string;
    loading?: 'lazy' | 'eager';
    /** `large` when it is shown bigger than about 100px. */
    size?: ArtSize;
  }

  let { src = null, seed, alt = '', loading = 'lazy', size = 'small' }: Props = $props();
  /** Addresses that didn't load for this `src`. In order: the right size, the address
   *  itself, and for a track the copy saved in its file, which outlives the site's. */
  let failed = $state<{ src: string | null; count: number }>({ src: null, count: 0 });
  const saved = $derived(/^track:\d+$/.test(seed) ? artwork(`/api/tracks/${seed.slice(6)}/cover`, size) : null);
  const options = $derived(src ? [...new Set([artwork(src, size), src, saved])].filter((o) => o !== null) : []);
  const art = $derived(options[failed.src === src ? failed.count : 0] ?? null);
  const fail = () => { failed = { src, count: (failed.src === src ? failed.count : 0) + 1 }; };
</script>

{#if art}
  <img class="cover-art" src={art} {alt} {loading} decoding="async" use:loadFade onerror={fail} onload={(e) => { if (art !== src && isPlaceholder(e.currentTarget as HTMLImageElement)) fail(); }} />
{:else}
  <img class="cover-art pixel" src={pixelCover(seed, theme.current)} {alt} decoding="async" />
{/if}

<style>
  .cover-art {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .pixel { image-rendering: pixelated; }
</style>
