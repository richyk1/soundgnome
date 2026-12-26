<script lang="ts">
  import { pop } from '../motion';

  let { label, playing = false, loading = false, disabled = false, title, onclick }: {
    label: string;
    playing?: boolean;
    loading?: boolean;
    disabled?: boolean;
    title?: string;
    onclick: () => void;
  } = $props();
</script>

<!-- Sits in the bottom-left corner of the card's square cover. -->
<span class="card-play" class:on={playing} {title}>
  <button aria-label={label} onclick={(e) => { e.stopPropagation(); onclick(); }} onkeydown={(e) => e.stopPropagation()} disabled={disabled || loading}>
    <i class="pxi {loading ? 'pxi-loader pxi-spin' : playing ? 'pxi-pause' : 'pxi-play'}" aria-hidden="true" use:pop={playing}></i>
  </button>
</span>

<style>
  .card-play {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    z-index: 2;
    display: flex;
    align-items: flex-end;
    aspect-ratio: 1;
    padding: 4px;
    pointer-events: none;
  }
  button {
    position: relative;
    isolation: isolate;
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--text-bright);
    font-size: 16px;
    cursor: pointer;
    pointer-events: auto;
  }
  /* A 32px chip inside the 44px target: opaque, so artwork never shows through the glyph. */
  button::before {
    content: '';
    position: absolute;
    inset: 6px;
    z-index: -1;
    border-radius: var(--radius-control);
    background: color-mix(in srgb, var(--bg) 88%, transparent);
    box-shadow: inset 0 0 0 1px var(--border-strong);
  }
  button:disabled { cursor: default; color: var(--muted-2); }
  .on button { color: var(--live); }

  @media (hover: hover) and (pointer: fine) {
    /* With a mouse the button comes up with the card, and stays while its track plays. */
    .card-play { opacity: 0; transition: opacity var(--motion-fast) var(--ease-out); }
    :global(.card:hover) .card-play,
    :global(.card:focus-within) .card-play,
    .card-play.on { opacity: 1; }
    button { width: 40px; height: 40px; }
    button::before { inset: 4px; }
    button:hover:not(:disabled)::before { background: var(--surface-2); }
  }
</style>
