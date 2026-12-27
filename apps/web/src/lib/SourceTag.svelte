<script lang="ts">
  // Where the audio of a track came from, on its cover.
  import PlatformMark, { platformColor } from './PlatformMark.svelte';
  import { platformLabel } from './library/platform';
  import type { ReferenceDto } from './types';

  let { references }: { references: ReferenceDto[] } = $props();

  // The provider is where the audio was downloaded. Without one it is the user's own
  // file, also when the track has a link to somewhere.
  const platform = $derived(references.find((r) => r.ref_type === 'Provider')?.platform ?? null);
  const color = $derived(platformColor(platform));
</script>

<span class="tag" style:color={color}>
  {#if platform && color}<PlatformMark {platform} />
  {:else}<i class="pxi {platform ? 'pxi-download' : 'pxi-upload'}" aria-hidden="true"></i>{/if}
  <span><span class="sr">From </span>{platform ? platformLabel(platform.toLowerCase().replace('_', '')) : 'Your upload'}</span>
</span>

<style>
  /* Always dark, so every brand colour reads on any cover and in any theme. */
  .tag {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 26px;
    padding: 0 9px;
    border-radius: 13px;
    background: #0a0a0a;
    color: #fff;
    font-size: 12px;
    font-weight: 600;
    line-height: 1;
    white-space: nowrap;
    pointer-events: none;
  }
  .tag .pxi { flex: none; font-size: 14px; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
</style>
