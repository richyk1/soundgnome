<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  let { search, children }: { search: Snippet; children: Snippet } = $props();
  let expanded = $state(false);
  let mobile = $state(false);
  let detailsEl: HTMLDetailsElement | undefined = $state();

  onMount(() => {
    const query = window.matchMedia('(max-width: 860px), (hover: none) and (pointer: coarse)');
    const syncLayout = () => { mobile = query.matches; expanded = !query.matches; };
    syncLayout();
    query.addEventListener('change', syncLayout);
    return () => query.removeEventListener('change', syncLayout);
  });

  // On phones the options float over the content, so a tap outside or Escape dismisses them.
  $effect(() => {
    if (!mobile || !expanded) return;
    function onPointerDown(e: PointerEvent) {
      if (detailsEl && !detailsEl.contains(e.target as Node)) expanded = false;
    }
    function onKeydown(e: KeyboardEvent) {
      if (e.key === 'Escape') { expanded = false; detailsEl?.querySelector('summary')?.focus(); }
    }
    document.addEventListener('pointerdown', onPointerDown);
    document.addEventListener('keydown', onKeydown);
    return () => {
      document.removeEventListener('pointerdown', onPointerDown);
      document.removeEventListener('keydown', onKeydown);
    };
  });
</script>

<div class="collection-toolbar on-ground">
  <div class="search-slot">
    {@render search()}
    <!-- Shown while the field is empty; the same key works on every library tab. -->
    <kbd class="search-kbd">S</kbd>
  </div>
  <details bind:this={detailsEl} bind:open={expanded}>
    <summary aria-label="Sort and view options" title="Sort and view options">
      <i class="pxi pxi-sliders-vertical" aria-hidden="true"></i>
    </summary>
    <div class="options">{@render children()}</div>
  </details>
</div>

<style>
  /* One toolbar for all four tabs, pinned under the header while the collection scrolls. */
  .collection-toolbar {
    position: sticky;
    top: var(--library-header-height, 0px);
    z-index: 10;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    min-width: 0;
    margin-bottom: 8px;
    padding: 4px 0 12px;
    --ground-x: calc(var(--sidebar-width) + var(--safe-left) + var(--space-page));
    --ground-y: calc(var(--safe-top) + var(--library-header-height, 0px));
    box-shadow: 0 1px 0 var(--border);
  }

  /* Search: one field with a 16px pixel glyph; tabs render `.pxi-search` + `input.search`. */
  .search-slot { position: relative; flex: 1 1 240px; max-width: 360px; min-width: 0; }
  .search-slot :global(.search) { width: 100%; max-width: none; box-sizing: border-box; padding-left: 36px; padding-right: 36px; }
  .search-kbd {
    position: absolute;
    right: 8px;
    top: 50%;
    translate: 0 -50%;
    padding: 1px 6px;
    border: 1px solid var(--border);
    border-radius: 4px;
    color: var(--muted-2);
    font-family: var(--font-mono);
    font-size: 12px;
    pointer-events: none;
  }
  .search-slot :global(.search:not(:placeholder-shown) ~ .search-kbd) { display: none; }
  .search-slot :global(.pxi-search) {
    position: absolute;
    left: 12px;
    top: 50%;
    translate: 0 -50%;
    z-index: 1;
    font-size: 16px;
    color: var(--muted-2);
    pointer-events: none;
  }

  details { display: contents; }
  summary { display: none; }
  .options { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; flex: 1 1 auto; min-width: 0; }
  .options :global(.opt-row) { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; min-width: 0; }
  .options :global(.view-toggle button) { justify-content: center; min-width: 36px; min-height: 34px; font-size: 16px; }
  .options :global(.filter-btn) { min-height: 36px; }
  .options :global(.count) { margin-left: 4px; white-space: nowrap; }

  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .collection-toolbar { display: block; margin-bottom: 4px; padding-bottom: 8px; }
    .search-kbd { display: none; }
    .search-slot { position: absolute; top: 4px; left: 0; right: 52px; max-width: none; }
    .search-slot :global(.search) { min-width: 0; min-height: 44px; font-size: 16px; }
    details { display: block; width: 100%; min-width: 0; }
    summary {
      display: flex;
      align-items: center;
      justify-content: center;
      margin-left: auto;
      width: 44px;
      height: 44px;
      padding: 0;
      list-style: none;
      border: 1px solid var(--border-strong);
      border-radius: var(--radius-control);
      box-sizing: border-box;
      color: var(--text);
      background: transparent;
      font-size: 16px;
      cursor: pointer;
      transition: background-color var(--motion-fast) var(--ease-out), border-color var(--motion-fast) var(--ease-out), color var(--motion-fast) var(--ease-out);
    }
    summary::-webkit-details-marker { display: none; }
    summary:active { background: var(--surface-2); }
    details[open] summary {
      color: var(--accent);
      border-color: color-mix(in srgb, var(--accent) 45%, transparent);
      background: var(--accent-muted);
    }

    /* The panel is a page-width band in the page's own ground, with hairline rows:
       it reads as the next part of the page rather than a floating card. */
    .options {
      position: absolute;
      top: 56px;
      left: calc(-1 * var(--space-page));
      right: calc(-1 * var(--space-page));
      z-index: 30;
      display: flex;
      flex-direction: column;
      align-items: stretch;
      gap: 0;
      padding: 0 var(--space-page);
      border-block: 1px solid var(--border);
      background: var(--bg);
      transform-origin: top;
    }
    .options :global(.opt-row) { min-height: 56px; padding: 6px 0; }
    .options :global(.opt-row + .opt-row) { border-top: 1px solid var(--border-soft); }
    .options :global(.sort-controls) { flex: 1 1 auto; }
    .options :global(.view-toggle button) { min-width: 44px; min-height: 44px; }
    .options :global(.filter-btn) { min-height: 44px; }
    .options :global(.count) { display: none; }
    details[open] .options { animation: menu-pop var(--motion-fast) var(--ease-out); }
  }
  @media (prefers-reduced-motion: reduce) { summary { transition: none; } details[open] .options { animation: none; } }
</style>
