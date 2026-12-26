<script lang="ts">
  import Dialog from './Dialog.svelte';
  import { MANAGE_PASSKEYS_URL, access, signOut } from './access.svelte';

  interface Props {
    open: boolean;
    onClose: () => void;
  }
  let { open, onClose }: Props = $props();

  const METHODS: Record<string, string> = {
    google: 'Google',
    passkeys: 'a passkey',
    onetimepin: 'an email code',
  };
  const method = $derived(access.account?.method ? METHODS[access.account.method] : undefined);
</script>

<Dialog {open} {onClose} title="Account" width={440}>
  <div class="identity">
    <span class="email">{access.account?.email ?? ''}</span>
    {#if method}<span class="method">Signed in with {method}</span>{/if}
  </div>

  <a class="row" href={MANAGE_PASSKEYS_URL} target="_blank" rel="noopener">
    <span>Manage passkeys</span>
    <i class="pxi pxi-external-link" aria-hidden="true"></i>
  </a>
  <button type="button" class="row" onclick={signOut}>Sign out</button>
</Dialog>

<style>
  .identity {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 12px 0 16px;
  }
  .email {
    font-size: 15px;
    font-weight: 500;
    color: var(--text-bright);
    overflow-wrap: anywhere;
  }
  .method { font-size: 13px; color: var(--muted); }

  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    width: 100%;
    min-height: 48px;
    padding: 0;
    border: 0;
    border-top: 1px solid var(--border-soft);
    border-radius: 0;
    background: none;
    color: var(--text-bright);
    font-family: inherit;
    font-size: 14px;
    font-weight: 500;
    text-align: left;
    text-decoration: none;
    cursor: pointer;
  }
  .row:hover { background: var(--surface); }
  .row .pxi { font-size: 16px; color: var(--muted); }
  .row:focus-visible { outline-offset: -2px; }
</style>
