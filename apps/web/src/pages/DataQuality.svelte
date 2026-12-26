<script lang="ts">
  import { slideIndicator } from '../lib/motion';
  import CleanupSection from '../lib/quality/CleanupSection.svelte';
  import DuplicatesSection from '../lib/quality/DuplicatesSection.svelte';
  import LinksSection from '../lib/quality/LinksSection.svelte';

  type Section = 'duplicates' | 'links' | 'cleanup';
  const sections: { value: Section; label: string }[] = [
    { value: 'duplicates', label: 'Duplicates' },
    { value: 'links', label: 'Online links' },
    { value: 'cleanup', label: 'Cleanup' },
  ];

  let {
    initialSection = 'duplicates',
    onOpenInLibrary,
  }: {
    initialSection?: 'duplicates' | 'cleanup';
    onOpenInLibrary?: (tab: 'artists' | 'albums', id: number) => void;
  } = $props();

  // The page is remounted on each visit, so reading the prop once is intended.
  // svelte-ignore state_referenced_locally
  let section: Section = $state(initialSection);
</script>

<div class="dq-page">
  <h1>Data quality</h1>

  <div class="tabs" role="tablist" aria-label="Data quality" use:slideIndicator>
    {#each sections as tab (tab.value)}
      <button
        role="tab"
        class="tab"
        class:active={section === tab.value}
        aria-selected={section === tab.value}
        onclick={() => { section = tab.value; }}
      >
        {tab.label}
      </button>
    {/each}
  </div>

  <!-- All three stay mounted so a scan or a half-reviewed list survives a tab switch. -->
  <div hidden={section !== 'duplicates'}><DuplicatesSection /></div>
  <div hidden={section !== 'links'}><LinksSection active={section === 'links'} {onOpenInLibrary} /></div>
  <div hidden={section !== 'cleanup'}><CleanupSection active={section === 'cleanup'} /></div>
</div>

<style>
  .dq-page {
    width: 100%;
    box-sizing: border-box;
    padding: var(--space-page);
  }
  h1 {
    margin: 0 0 20px;
    font-size: 28px;
    font-weight: 600;
    line-height: 1.05;
    letter-spacing: -0.035em;
  }
  @media (min-width: 768px) {
    h1 { font-size: 32px; }
  }
</style>
