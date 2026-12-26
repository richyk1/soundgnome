<script lang="ts">
  import { onMount } from 'svelte';

  interface Props {
    message: string;
    confirmLabel: string;
    busyLabel?: string;
    danger?: boolean;
    busy?: boolean;
    oncancel: () => void;
    onconfirm: () => void;
  }

  let { message, confirmLabel, busyLabel = 'Working…', danger = false, busy = false, oncancel, onconfirm }: Props = $props();

  let cancelButton: HTMLButtonElement | undefined = $state();

  // Focus starts on Cancel so a stray Enter never confirms a destructive step.
  onMount(() => cancelButton?.focus());
</script>

<svelte:window onkeydown={(event) => { if (event.key === 'Escape' && !busy) oncancel(); }} />

<div class="confirm" role="group" aria-label="Confirm">
  <p class="confirm-message" role="alert">{message}</p>
  <div class="confirm-actions">
    <button class="btn-secondary btn-sm" bind:this={cancelButton} onclick={oncancel} disabled={busy}>Cancel</button>
    <button class={danger ? 'btn-danger btn-sm' : 'btn-primary btn-sm'} onclick={onconfirm} disabled={busy}>
      {#if busy}
        <i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>{busyLabel}
      {:else}
        {confirmLabel}
      {/if}
    </button>
  </div>
</div>

<style>
  .confirm {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px 16px;
    width: 100%;
    animation: confirm-in var(--motion-fast) var(--ease-out);
  }
  .confirm-message {
    flex: 1 1 260px;
    margin: 0;
    font-size: 14px;
    line-height: 1.4;
    color: var(--text-bright);
    overflow-wrap: anywhere;
  }
  .confirm-actions {
    display: flex;
    gap: 8px;
    margin-left: auto;
  }
  @keyframes confirm-in {
    from { opacity: 0; }
  }
  @media (prefers-reduced-motion: reduce) {
    .confirm { animation: none; }
  }
</style>
