<script lang="ts">
  import { fly } from 'svelte/transition';
  import { duration, roll } from '../motion';

  let { noun, count, picking, saving, onStart, onCancelPicking, onClear }: {
    /** "artist" or "album". */
    noun: string;
    count: number;
    /** Choosing which one to keep. */
    picking: boolean;
    saving: boolean;
    onStart: () => void;
    onCancelPicking: () => void;
    onClear: () => void;
  } = $props();
</script>

<div class="merge-bar merge-fab" role="region" aria-label="Merge {noun}s" transition:fly={{ y: 16, duration: duration(200) }}>
  {#if picking}
    <span class="hint">Choose the {noun} to keep</span>
    <button class="btn-cancel btn-sm" onclick={onCancelPicking} disabled={saving}>Cancel<kbd class="key" aria-hidden="true">Esc</kbd></button>
  {:else}
    <span class="selected"><span class="n" use:roll={count}>{count}</span> selected</span>
    <button class="btn-save btn-sm" onclick={onStart} disabled={saving}>
      {#if saving}<i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Merging…{:else}Merge<kbd class="key" aria-hidden="true">M</kbd>{/if}
    </button>
    <button class="btn-ghost btn-sm clear" onclick={onClear} title="Clear selection (Esc)" aria-label="Clear selection">
      <i class="pxi pxi-close" aria-hidden="true"></i>
    </button>
  {/if}
</div>

<style>
  .merge-bar {
    position: fixed;
    left: 50%;
    top: calc(var(--app-top, 0px) + var(--app-height, 100dvh) - var(--app-bottom-clearance, 144px));
    translate: -50% -100%;
    z-index: 200;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: center;
    gap: 8px;
    width: max-content;
    max-width: calc(100vw - 2rem);
    box-sizing: border-box;
    padding: 8px 8px 8px 16px;
    border: 1px solid var(--float-border);
    border-radius: var(--radius-panel);
    background: var(--float);
    box-shadow: var(--float-shadow);
    font-size: 14px;
  }
  .selected { font-variant-numeric: tabular-nums; color: var(--text-bright); }
  .n { display: inline-block; }
  .hint { color: var(--text-bright); font-weight: 500; }
  .clear { padding: 0; width: 32px; border-color: transparent; }
  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .clear { width: 44px; }
  }
</style>
