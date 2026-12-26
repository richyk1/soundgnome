<script lang="ts">
  import { onMount } from 'svelte';
  import { fly } from 'svelte/transition';
  import { duration } from '../lib/motion';
  import { onPWAUpdate, refreshPWA, isPWAAvailable } from '../lib/pwa';

  let showUpdatePrompt = $state(false);

  onMount(() => {
    if (!isPWAAvailable()) return;
    return onPWAUpdate(() => {
      showUpdatePrompt = true;
    });
  });

  function handleUpdate() {
    refreshPWA();
    showUpdatePrompt = false;
  }
</script>

{#if showUpdatePrompt}
  <div
    class="pwa-update-prompt"
    role="status"
    in:fly={{ y: 8, duration: duration(200) }}
    out:fly={{ y: 8, duration: duration(120) }}
  >
    <p>A new version is ready.</p>
    <div class="pwa-update-actions">
      <button type="button" class="btn-ghost" onclick={() => (showUpdatePrompt = false)}>Later</button>
      <button type="button" class="btn-primary" onclick={handleUpdate}>Update</button>
    </div>
  </div>
{/if}

<style>
  /* Above the phone dock, bottom-right on desktop. */
  .pwa-update-prompt {
    position: fixed;
    right: calc(var(--safe-right) + 24px);
    bottom: var(--app-bottom-clearance);
    z-index: 1000;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    width: max-content;
    max-width: calc(100vw - 48px);
    padding: 12px 12px 12px 16px;
    background: var(--float);
    border: 1px solid var(--float-border);
    border-radius: var(--radius-card);
    box-shadow: var(--float-shadow);
  }

  p {
    margin: 0;
    font-size: 14px;
    line-height: 1.45;
    color: var(--text-bright);
  }

  .pwa-update-actions {
    display: flex;
    gap: 8px;
  }

  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .pwa-update-prompt {
      left: calc(var(--safe-left) + 16px);
      right: calc(var(--safe-right) + 16px);
      width: auto;
    }
    .pwa-update-actions button { min-height: 44px; }
  }
</style>
