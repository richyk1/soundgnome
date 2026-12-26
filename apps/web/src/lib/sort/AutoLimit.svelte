<script lang="ts">
  // How certain a match has to be to go without asking, and what that covers now.
  import { getAutoApprove } from '../api';

  let { value, onchange }: { value: number; onchange: (from: number) => void } = $props();

  const LIMITS = [0.85, 0.9, 0.95];
  let covers: number | null = $state(null);

  $effect(() => {
    const at = value;
    void getAutoApprove(at).then(
      ({ matches }) => { if (at === value) covers = matches; },
      () => { covers = null; },
    );
  });
</script>

<div class="limits" role="radiogroup" aria-label="How certain a match has to be">
  {#each LIMITS as limit (limit)}
    <button type="button" role="radio" class="filter-btn" class:active={value === limit} aria-checked={value === limit} onclick={() => onchange(limit)}>
      {Math.round(limit * 100)}%
    </button>
  {/each}
</div>
<p>
  {#if covers !== null}{covers === 0 ? 'None are waiting right now.' : `${covers.toLocaleString()} waiting right now.`}{/if}
  You are still asked when the length or version differs, or when you have the song already.
</p>

<style>
  .limits { display: flex; gap: 8px; }
  .limits button { min-width: 64px; justify-content: center; }
  p { margin: 12px 0 0; max-width: 64ch; font-size: 13px; line-height: 1.45; color: var(--muted); }
  @media (max-width: 860px), (hover: none) and (pointer: coarse) { .limits button { min-height: 44px; } }
</style>
