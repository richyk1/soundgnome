<script lang="ts">
  import { MANAGE_PASSKEYS_URL, access, mfaDeviceUrl, signOut } from './access.svelte';

  interface Props {
    open: boolean;
    onClose: () => void;
  }
  let { open, onClose }: Props = $props();

  let dialogEl: HTMLDialogElement | undefined = $state(undefined);

  $effect(() => {
    if (!dialogEl) return;
    if (open) {
      if (!dialogEl.open) dialogEl.showModal();
    } else {
      if (dialogEl.open) dialogEl.close();
    }
  });

  const METHODS: Record<string, string> = {
    google: 'Google',
    passkeys: 'a passkey',
    onetimepin: 'an email code',
  };
  const method = $derived(access.account?.method ? METHODS[access.account.method] : undefined);
  const mfaUrl = $derived(open ? mfaDeviceUrl() : null);
</script>

<dialog
  bind:this={dialogEl}
  onclose={onClose}
  onclick={(e) => { if (e.target === dialogEl) onClose(); }}
  onkeydown={(e) => { if (e.key === 'Escape') onClose(); }}
  class="account-dialog"
  aria-labelledby="account-dialog-title"
>
  <div class="dialog-header">
    <h2 id="account-dialog-title">Account</h2>
    <button class="dialog-close" onclick={onClose} aria-label="Close">
      <i class="pxi pxi-close" aria-hidden="true"></i>
    </button>
  </div>

  <div class="dialog-body">
    <div class="identity">
      <i class="pxi pxi-user" aria-hidden="true"></i>
      <div class="identity-meta">
        <span class="email">{access.account?.email ?? ''}</span>
        {#if method}<span class="desc">Signed in with {method}</span>{/if}
      </div>
    </div>

    <a class="row" href={MANAGE_PASSKEYS_URL} target="_blank" rel="noopener">
      <i class="pxi pxi-lock" aria-hidden="true"></i>
      <span class="row-meta">
        <span class="row-name">Manage passkeys</span>
        <span class="desc">Add, rename, or delete the passkeys you sign in with</span>
      </span>
      <i class="pxi pxi-external-link" aria-hidden="true"></i>
    </a>
    {#if mfaUrl}
      <a class="row" href={mfaUrl} target="_blank" rel="noopener">
        <i class="pxi pxi-plus" aria-hidden="true"></i>
        <span class="row-meta">
          <span class="row-name">Add a second step</span>
          <span class="desc">Authenticator app, security key, or this device</span>
        </span>
        <i class="pxi pxi-external-link" aria-hidden="true"></i>
      </a>
    {/if}

    <button class="row" onclick={signOut}>
      <i class="pxi pxi-unlink" aria-hidden="true"></i>
      <span class="row-meta"><span class="row-name">Sign out</span></span>
    </button>
  </div>
</dialog>

<style>
  .account-dialog {
    position: fixed;
    top: calc(var(--app-top, 0px) + 16px);
    bottom: auto;
    margin: 0 auto;
    width: min(440px, calc(100vw - 32px));
    max-height: calc(var(--app-height, 100dvh) - 32px);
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
  }
  .account-dialog::backdrop { background: var(--overlay); }

  .dialog-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 16px 16px 14px 20px;
    border-bottom: 1px solid var(--border);
  }
  .dialog-header h2 {
    margin: 0;
    font-size: 18px;
    line-height: 1.3;
  }
  .dialog-close {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    width: 36px;
    height: 36px;
    padding: 0;
    border: 1px solid transparent;
    border-radius: var(--radius-control);
    background: none;
    color: var(--muted);
    font-size: 16px;
    cursor: pointer;
  }
  .dialog-close:hover { background: var(--surface-2); color: var(--text-bright); }

  .dialog-body {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 16px 20px 20px;
  }

  .identity {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 4px 12px 12px;
  }
  .identity .pxi { flex-shrink: 0; font-size: 24px; color: var(--accent); }
  .identity-meta,
  .row-meta {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .email {
    font-size: 15px;
    font-weight: 500;
    color: var(--text-bright);
    overflow-wrap: anywhere;
  }
  .desc { font-size: 12px; color: var(--muted-2); }

  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: 48px;
    padding: 10px 12px;
    box-sizing: border-box;
    border: 1px solid var(--border);
    border-radius: var(--radius-control);
    background: var(--surface);
    color: var(--text);
    font-family: inherit;
    text-align: left;
    text-decoration: none;
    cursor: pointer;
  }
  .row:hover { background: var(--surface-2); border-color: var(--border-strong); }
  .row .pxi { flex-shrink: 0; font-size: 16px; color: var(--muted); }
  .row-name { font-size: 14px; font-weight: 500; color: var(--text-bright); }
</style>
