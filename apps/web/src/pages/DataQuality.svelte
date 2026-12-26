<script lang="ts">
  import { currentSection, replaceSection } from '../lib/place';
  import { slideIndicator } from '../lib/motion';
  import CleanupSection from '../lib/quality/CleanupSection.svelte';
  import DuplicatesSection from '../lib/quality/DuplicatesSection.svelte';
  import LinksSection from '../lib/quality/LinksSection.svelte';
  import Validations from './Validations.svelte';

  type Section = 'review' | 'duplicates' | 'links' | 'cleanup';
  const sections: { value: Section; label: string }[] = [
    { value: 'review', label: 'Review' },
    { value: 'duplicates', label: 'Duplicates' },
    { value: 'links', label: 'Online links' },
    { value: 'cleanup', label: 'Cleanup' },
  ];

  let {
    onReviewed,
    onOpenInLibrary,
  }: {
    /** A track was added to the library or removed. */
    onReviewed?: () => void;
    onOpenInLibrary?: (tab: 'artists' | 'albums', id: number) => void;
  } = $props();

  const landed = currentSection(sections.map((tab) => tab.value));
  let section: Section = $state(landed);

  // Sections load on first visit (the duplicate scan alone takes seconds), then
  // stay mounted, so a scan or a half-reviewed list survives a tab switch.
  let opened: Section[] = $state([landed]);

  function open(next: Section) {
    section = next;
    replaceSection(next);
    if (!opened.includes(next)) opened.push(next);
  }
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
        onclick={() => open(tab.value)}
      >
        {tab.label}
      </button>
    {/each}
  </div>

  {#if opened.includes('review')}
    <div hidden={section !== 'review'}><Validations {onReviewed} /></div>
  {/if}
  {#if opened.includes('duplicates')}
    <div hidden={section !== 'duplicates'}><DuplicatesSection /></div>
  {/if}
  {#if opened.includes('links')}
    <div hidden={section !== 'links'}><LinksSection active={section === 'links'} {onOpenInLibrary} /></div>
  {/if}
  {#if opened.includes('cleanup')}
    <div hidden={section !== 'cleanup'}><CleanupSection active={section === 'cleanup'} /></div>
  {/if}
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
