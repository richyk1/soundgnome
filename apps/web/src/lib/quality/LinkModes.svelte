<script lang="ts">
  export type LinkMode = 'problems' | 'online';

  let { mode, onselect }: { mode: LinkMode; onselect: (next: LinkMode) => void } = $props();
</script>

<div class="filter-group" role="group" aria-label="Kind of link check">
  <button class="filter-btn" class:active={mode === 'problems'} aria-pressed={mode === 'problems'} onclick={() => onselect('problems')}>
    Library problems
  </button>
  <button class="filter-btn" class:active={mode === 'online'} aria-pressed={mode === 'online'} onclick={() => onselect('online')}>
    Online check
  </button>
</div>
