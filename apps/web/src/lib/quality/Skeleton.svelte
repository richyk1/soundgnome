<script lang="ts">
  /** Placeholder rows shaped like the list that is loading. */
  let { rows = 4, lines = 1 }: { rows?: number; lines?: number } = $props();
</script>

<ul class="skeleton" aria-hidden="true">
  {#each { length: rows } as _}
    <li>
      <div class="sk sk-title"></div>
      {#each { length: lines } as _}
        <div class="sk sk-line"></div>
      {/each}
    </li>
  {/each}
</ul>

<style>
  .skeleton {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  li {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 16px 0;
  }
  li + li { border-top: 1px solid var(--border-soft); }
  .sk-title { width: 34%; height: 14px; }
  .sk-line { width: 62%; height: 12px; }
</style>
