<script lang="ts">
  // Connects YouTube Music the way a TV does: show a code, wait for the approval.
  import { onMount } from 'svelte';
  import { beginYoutubeMusicLogin, cancelYoutubeMusicLogin, getYoutubeMusicStatus, type YoutubeMusicStatusDto } from './api';

  let { onConnected }: { onConnected: () => void } = $props();

  let login: YoutubeMusicStatusDto['login'] = $state(null);
  let starting = $state(false);
  let copied = $state(false);
  let problem: string | null = $state(null);

  async function check() {
    if (!login) return;
    try {
      const status = await getYoutubeMusicStatus();
      if (status.connected) onConnected();
      else if (login && !status.login) problem = 'The code was not approved in time. Get a new one.';
      login = status.connected ? null : status.login;
    } catch {
      // The next round will do.
    }
  }

  onMount(() => {
    // A code asked for earlier may still be waiting.
    void getYoutubeMusicStatus().then((s) => (login = s.login)).catch(() => {});
    const timer = setInterval(() => void check(), 3000);
    return () => clearInterval(timer);
  });

  async function begin() {
    starting = true;
    problem = null;
    copied = false;
    try {
      login = (await beginYoutubeMusicLogin()).login;
    } catch {
      problem = "Couldn't get a code from Google. Try again.";
    }
    starting = false;
  }

  async function cancel() {
    login = null;
    await cancelYoutubeMusicLogin().catch(() => {});
  }

  /** Runs on the way to Google, so the code only needs pasting there. */
  function copy(code: string) {
    navigator.clipboard?.writeText(code).then(() => (copied = true), () => {});
  }
</script>

{#if login}
  {@const { code, url } = login}
  <div class="waiting">
    <p>Enter this code at Google and allow access. Google calls it YouTube on TV.</p>
    <p class="code">{code}</p>
    <div class="actions">
      <a class="btn-primary" href={url} target="_blank" rel="noopener noreferrer" onclick={() => copy(code)}>Copy code and open Google</a>
      <button class="btn-secondary" onclick={cancel}>Cancel</button>
    </div>
    <p class="note" role="status">
      <i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>{copied ? 'Code copied. Waiting for your approval' : 'Waiting for your approval'}
    </p>
  </div>
{:else}
  <button class="btn-primary" onclick={begin} disabled={starting}>{starting ? 'Getting a code' : 'Connect YouTube Music'}</button>
{/if}
{#if problem}<p class="problem" role="alert">{problem}</p>{/if}

<style>
  .waiting { display: flex; flex-direction: column; align-items: flex-start; gap: 12px; }
  p { margin: 0; max-width: 60ch; font-size: 14px; line-height: 1.45; }
  .code { font-size: 28px; font-weight: 600; font-variant-numeric: tabular-nums; color: var(--text-bright); user-select: all; }
  .actions { display: flex; flex-wrap: wrap; gap: 8px; }
  .actions a { text-decoration: none; }
  .note { font-size: 13px; color: var(--muted); }
  .note .pxi { margin-right: 6px; font-size: 16px; vertical-align: -3px; }
  .problem { margin-top: 8px; font-size: 13px; color: var(--error); }
  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .actions > * { min-height: 44px; }
  }
</style>
