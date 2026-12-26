<script lang="ts">
  // The one dialog shell for Help, Theme and Account: title, close button,
  // scrolling body. Opening and closing animate with CSS only (@starting-style
  // and allow-discrete); a browser without them simply shows and hides.
  import type { Snippet } from 'svelte';

  interface Props {
    open: boolean;
    onClose: () => void;
    title: string;
    /** Content width in px on wide screens. */
    width?: number;
    children: Snippet;
  }
  let { open, onClose, title, width = 480, children }: Props = $props();

  const titleId = $props.id();
  let dialogEl: HTMLDialogElement | undefined = $state(undefined);

  $effect(() => {
    if (!dialogEl) return;
    if (open) { if (!dialogEl.open) dialogEl.showModal(); }
    else if (dialogEl.open) dialogEl.close();
  });
</script>

<dialog
  bind:this={dialogEl}
  onclose={onClose}
  onclick={(e) => { if (e.target === dialogEl) onClose(); }}
  class="dialog"
  style:--dialog-width="{width}px"
  aria-labelledby={titleId}
>
  <header class="dialog-header">
    <h2 id={titleId}>{title}</h2>
    <button type="button" class="dialog-close" onclick={onClose} aria-label="Close">
      <i class="pxi pxi-close" aria-hidden="true"></i>
    </button>
  </header>
  <div class="dialog-body">
    {@render children()}
  </div>
</dialog>

<style>
  .dialog {
    --dialog-top: min(10vh, 88px);
    position: fixed;
    top: calc(var(--app-top, 0px) + var(--dialog-top));
    bottom: auto;
    margin: 0 auto;
    width: min(var(--dialog-width), calc(100vw - 32px));
    max-height: calc(var(--app-height, 100dvh) - var(--dialog-top) - 16px);
    padding: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    box-sizing: border-box;
    background: var(--float);
    border: 1px solid var(--float-border);
    border-radius: var(--radius-panel);
    box-shadow: var(--float-shadow);
    color: var(--text);
    font-family: var(--font-body);
    /* Closed state: this is where it leaves to. */
    opacity: 0;
    translate: 0 8px;
    transition:
      opacity var(--motion-fast) var(--ease-out),
      translate var(--motion-fast) var(--ease-out),
      overlay var(--motion-fast) allow-discrete,
      display var(--motion-fast) allow-discrete;
  }
  .dialog::backdrop {
    background: var(--overlay);
    opacity: 0;
    transition:
      opacity var(--motion-fast) var(--ease-out),
      overlay var(--motion-fast) allow-discrete,
      display var(--motion-fast) allow-discrete;
  }
  /* Beats the global dialog entrance keyframes: these dialogs use transitions. */
  .dialog[open] {
    opacity: 1;
    translate: 0 0;
    animation: none;
    transition-duration: var(--motion-normal), var(--motion-normal), var(--motion-normal), var(--motion-normal);
  }
  .dialog[open]::backdrop {
    opacity: 1;
    animation: none;
    transition-duration: var(--motion-normal), var(--motion-normal), var(--motion-normal);
  }
  @starting-style {
    .dialog[open] { opacity: 0; translate: 0 8px; }
    .dialog[open]::backdrop { opacity: 0; }
  }

  .dialog-header {
    position: sticky;
    top: 0;
    z-index: 1;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 12px 12px 12px 24px;
    background: var(--float);
    border-bottom: 1px solid var(--border);
  }
  .dialog-header h2 {
    margin: 0;
    font-size: 16px;
    font-weight: 600;
    line-height: 1.35;
  }
  .dialog-close {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    width: 36px;
    height: 36px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-control);
    background: none;
    color: var(--muted);
    font-size: 16px;
    cursor: pointer;
  }
  .dialog-close:hover { background: var(--surface-2); color: var(--text-bright); }

  .dialog-body { padding: 8px 24px 24px; }

  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .dialog { --dialog-top: 16px; }
    .dialog-header { padding: 8px 8px 8px 16px; }
    .dialog-close { width: 44px; height: 44px; }
    .dialog-body { padding: 8px 16px 20px; }
  }
</style>
