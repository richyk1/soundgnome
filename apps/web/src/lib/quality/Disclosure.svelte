<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    label: string;
    /** Shown after the label; leave out when the label already says it. */
    count?: number;
    children: Snippet;
    onopen?: () => void;
  }

  let { label, count, children, onopen }: Props = $props();

  let open = $state(false);
  const panelId = `disclosure-${Math.random().toString(36).slice(2, 8)}`;

  function toggle() {
    open = !open;
    if (open) onopen?.();
  }
</script>

<div class="disclosure" class:open>
  <button class="toggle" type="button" aria-expanded={open} aria-controls={panelId} onclick={toggle}>
    <i class="pxi pxi-chevron-right" aria-hidden="true"></i>
    <span>{label}</span>
    {#if count != null}<span class="count-text">{count}</span>{/if}
  </button>
  <div class="panel" id={panelId} inert={!open}>
    <div class="panel-inner">
      {@render children()}
    </div>
  </div>
</div>

<style>
  .toggle {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 36px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--muted);
    font-family: inherit;
    font-size: 14px;
    font-weight: 500;
    cursor: pointer;
  }
  .toggle:hover { color: var(--text-bright); }
  .toggle .pxi {
    font-size: 16px;
    transition: transform var(--motion-fast) var(--ease-out);
  }
  .open .toggle .pxi { transform: rotate(90deg); }
  .count-text {
    font-variant-numeric: tabular-nums;
    color: var(--muted-2);
  }
  .panel {
    display: grid;
    grid-template-rows: 0fr;
    transition: grid-template-rows var(--motion-normal) var(--ease-out);
  }
  .open .panel { grid-template-rows: 1fr; }
  .panel-inner {
    min-height: 0;
    overflow: hidden;
  }
  @media (prefers-reduced-motion: reduce) {
    .panel, .toggle .pxi { transition: none; }
  }
</style>
