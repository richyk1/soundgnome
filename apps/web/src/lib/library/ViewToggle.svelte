<script lang="ts">
  import { runNavigation } from '../navigation-motion';

  type View = 'list' | 'grid';
  let { value, onChange }: { value: View; onChange: (view: View) => void } = $props();

  // The list and the grid cross-fade into each other instead of snapping.
  function choose(view: View) {
    if (view !== value) void runNavigation(() => onChange(view));
  }
</script>

<div class="view-toggle" role="group" aria-label="View">
  <button class:active={value === 'list'} aria-pressed={value === 'list'} onclick={() => choose('list')} title="List" aria-label="List view">
    <i class="pxi pxi-list-box" aria-hidden="true"></i>
  </button>
  <button class:active={value === 'grid'} aria-pressed={value === 'grid'} onclick={() => choose('grid')} title="Grid" aria-label="Grid view">
    <i class="pxi pxi-grid-2x2-2" aria-hidden="true"></i>
  </button>
</div>
