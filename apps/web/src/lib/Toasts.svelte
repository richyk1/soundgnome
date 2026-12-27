<script lang="ts">
  import { flip } from 'svelte/animate';
  import { fly } from 'svelte/transition';
  import { duration } from './motion';
  import { toasts, type Toast } from './toasts.svelte';

  const ICONS: Record<Toast['kind'], string> = { offline: 'cloud', success: 'check', error: 'square-alert' };
</script>

<div class="toasts">
  {#each toasts.list as toast (toast.id)}
    <div
      class="toast {toast.kind}"
      class:shrunk={toast.shrunk}
      role={toast.kind === 'error' ? 'alert' : 'status'}
      animate:flip={{ duration: duration(200) }}
      transition:fly={{ y: -12, duration: duration(200) }}
    >
      {#if toast.shrunk}<span class="small"><i class="pxi pxi-{ICONS[toast.kind]}" aria-hidden="true"></i>{toast.short}</span>{:else}
      <span class="mark"><i class="pxi pxi-{ICONS[toast.kind]}" aria-hidden="true"></i></span>
      <p><strong>{toast.text}</strong>{#if toast.detail}<span>{toast.detail}</span>{/if}</p>
      <button type="button" onclick={() => (toast.short ? toasts.shrink(toast.id) : toasts.dismiss(toast.id))} aria-label="Dismiss"><i class="pxi pxi-close" aria-hidden="true"></i></button>
      {/if}
    </div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    top: calc(var(--app-top) + var(--safe-top) + 16px);
    right: calc(var(--safe-right) + 24px);
    z-index: 200;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 8px;
    width: min(380px, calc(100vw - 32px));
    pointer-events: none;
  }
  .toast {
    --tone: var(--accent);
    box-sizing: border-box;
    width: 100%;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 6px 10px 12px;
    border: 1px solid var(--float-border);
    border-radius: var(--radius-card);
    background: var(--float);
    box-shadow: var(--float-shadow);
    color: var(--text);
    pointer-events: auto;
  }
  .toast.shrunk { width: auto; padding: 0; }
  .small { display: flex; align-items: center; gap: 8px; height: 30px; padding: 0 12px 0 10px; font-size: 13px; font-weight: 500; color: var(--text-bright); }
  .small .pxi { font-size: 16px; color: var(--tone); }
  .toast.success { --tone: var(--success); }
  .toast.error { --tone: var(--error); }
  .mark {
    flex: none;
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: var(--radius-control);
    background: color-mix(in srgb, var(--tone) 16%, transparent);
    color: var(--tone);
    font-size: 20px;
  }
  p { flex: 1; min-width: 0; margin: 0; font-size: 13px; line-height: 1.4; color: var(--muted); overflow-wrap: anywhere; }
  strong { display: block; font-size: 14px; font-weight: 600; color: var(--text-bright); }
  button {
    flex: none;
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    border: 0;
    border-radius: var(--radius-control);
    background: none;
    color: var(--muted);
    font-size: 16px;
    cursor: pointer;
  }
  button:hover { color: var(--text-bright); }
  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .toasts { top: calc(var(--app-top) + var(--safe-top) + 8px); right: 50%; transform: translateX(50%); align-items: center; }
  }
</style>
