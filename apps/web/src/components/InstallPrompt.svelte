<script lang="ts">
  import { canInstall, dismissInstall, install, startInstall } from '../lib/install.svelte';
</script>

{#if canInstall() && !install.dismissed}
  <div class="install">
    <button type="button" class="install-btn" onclick={startInstall}>
      <i class="pxi pxi-download" aria-hidden="true"></i>Install app
    </button>
    <button type="button" class="install-close" onclick={dismissInstall} aria-label="Hide install button">
      <i class="pxi pxi-close" aria-hidden="true"></i>
    </button>
  </div>
  {#if install.iosHint}
    <p class="ios-hint">In Safari, tap Share, then Add to Home Screen.</p>
  {/if}
{/if}

<style>
  /* Sits with the sidebar rows. */
  .install {
    display: flex;
    align-items: center;
    margin-bottom: 4px;
  }
  .install-btn,
  .install-close {
    border: 0;
    border-radius: var(--radius-control);
    background: none;
    color: var(--muted);
    font-family: var(--font-body);
    cursor: pointer;
  }
  .install-btn {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 10px;
    min-height: 36px;
    padding: 0 10px;
    font-size: 14px;
    font-weight: 500;
    text-align: left;
  }
  .install-close {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    width: 36px;
    height: 36px;
    padding: 0;
  }
  .install-btn .pxi { font-size: 16px; color: var(--muted-2); }
  .install-close .pxi { font-size: 14px; }
  .install-btn:hover,
  .install-close:hover { background: var(--surface); color: var(--text-bright); }
  .ios-hint {
    margin: 0 0 8px;
    padding: 0 10px;
    font-size: 13px;
    line-height: 1.45;
    color: var(--muted);
  }
</style>
