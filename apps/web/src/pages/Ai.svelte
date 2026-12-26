<script lang="ts">
  import { onMount } from 'svelte';
  import { fly, slide } from 'svelte/transition';
  import { duration, slideIndicator } from '../lib/motion';
  import ModelPicker from '../lib/ModelPicker.svelte';
  import {
    connectOpenRouter,
    exchangeOpenRouterCode,
    finishOpenRouter,
    getAiStatus,
    getAiUsage,
    listAiModels,
    modelPrice,
    removeAiConnection,
    saveAiConnection,
    updateAiOptions,
    type AiConnection,
    type AiModelDto,
    type AiProvider,
    type AiStatusDto,
    type OpenRouterLogin,
    type OpenRouterResult,
    type AiUsageDto,
  } from '../lib/ai';

  interface Props {
    onNavigateLog: () => void;
  }
  let { onNavigateLog }: Props = $props();

  const PROVIDERS: { id: AiProvider; label: string; note: string }[] = [
    { id: 'openrouter', label: 'OpenRouter', note: 'One account for many models. OpenRouter bills you for what you use.' },
    { id: 'custom', label: 'Other server', note: 'Any service that works like the OpenAI API, such as OpenAI or LiteLLM.' },
    { id: 'ollama', label: 'Ollama', note: 'Models on your own hardware. No key needed.' },
  ];

  let status = $state<AiStatusDto | null>(null);
  let usage = $state<AiUsageDto | null>(null);
  let loading = $state(true);
  let busy: 'connect' | 'save' | 'remove' | 'options' | null = $state(null);
  let error: string | null = $state(null);
  let success: string | null = $state(null);

  let provider: AiProvider = $state('openrouter');
  let apiKey = $state('');
  let baseUrl = $state('');
  let model = $state('');
  let editingKey = $state(false);
  /** An OpenRouter login waiting for its code to be pasted. */
  let login: OpenRouterLogin | null = $state(null);
  let code = $state('');

  let models: AiModelDto[] = $state([]);
  let modelsLoading = $state(false);
  let modelsError: string | null = $state(null);
  let modelsRequest = 0;

  const connected = $derived(status !== null && status.source !== 'none');
  const isCurrent = $derived(connected && status?.provider === provider);
  // The server only reuses a saved key for the address it was entered for.
  const sameAddress = $derived(
    isCurrent
      && (provider === 'openrouter' || trimUrl(baseUrl) === trimUrl(status?.base_url ?? '')),
  );
  const keepsKey = $derived(sameAddress && status?.has_key === true && !editingKey);
  const chosen = $derived(models.find((m) => m.id === model.trim()));
  const canSave = $derived(
    provider === 'openrouter'
      ? keepsKey || apiKey.trim() !== ''
      : model.trim() !== '' && (provider === 'ollama' || baseUrl.trim() !== ''),
  );
  const modelHint = $derived.by(() => {
    if (modelsLoading) return 'Loading models…';
    if (chosen && chosen.input_price !== null && chosen.output_price !== null) {
      return `${modelPrice(chosen.input_price)} in, ${modelPrice(chosen.output_price)} out per million tokens`;
    }
    if (models.length > 0 && model.trim() && !chosen) {
      return "Not in this provider's list. Check the name, or choose another.";
    }
    if (models.length > 0) return `${models.length} models available`;
    if (modelsError) return `Couldn't list models. ${modelsError} You can still type a name.`;
    return '';
  });
  const providerNote = $derived(PROVIDERS.find((p) => p.id === provider)?.note);
  const usesProvider = (id: AiProvider) => provider === id;
  const awaitingCode = $derived(provider === 'openrouter' && login !== null && !keepsKey);
  const showAccount = $derived(provider === 'openrouter' && !keepsKey);
  const showKey = $derived(!usesProvider('ollama') && !awaitingCode);
  // Until there is a key to test, connecting is the one thing to do.
  const showSave = $derived(!awaitingCode && (provider !== 'openrouter' || keepsKey || apiKey.trim() !== ''));

  function trimUrl(url: string): string {
    return url.trim().replace(/\/+$/, '');
  }

  const dollars = (value: number) => `$${value.toFixed(2)}`;

  /** Brings a message the user is waiting for into view. */
  function reveal(node: HTMLElement) {
    node.scrollIntoView({ block: 'nearest' });
  }

  function fail(e: unknown) {
    success = null;
    error = e instanceof Error ? e.message : String(e);
  }

  /** Show the connection in effect in the form. */
  function apply(next: AiStatusDto) {
    status = next;
    provider = next.provider ?? 'openrouter';
    baseUrl = next.base_url ?? '';
    model = next.model ?? (provider === 'openrouter' ? next.default_model : '');
    apiKey = '';
    editingKey = false;
    login = null;
    loadModels();
    loadUsage();
  }

  function pickProvider(id: AiProvider) {
    if (id === provider || !status) return;
    provider = id;
    const current = status.provider === id;
    baseUrl = current ? (status.base_url ?? '') : id === 'ollama' ? 'http://localhost:11434' : '';
    model = (current ? status.model : null) ?? (id === 'openrouter' ? status.default_model : '');
    apiKey = '';
    editingKey = false;
    login = null;
    error = success = null;
    loadModels();
  }

  function connection(): AiConnection {
    return {
      provider,
      api_key: apiKey.trim() || undefined,
      base_url: provider === 'openrouter' ? undefined : baseUrl.trim() || undefined,
      model: model.trim() || undefined,
    };
  }

  /** Suggestions only: a server that can't list its models still works by name. */
  async function loadModels() {
    const id = ++modelsRequest;
    models = [];
    modelsError = null;
    modelsLoading = false;
    if (provider === 'custom' && !baseUrl.trim()) return;
    if (provider === 'ollama' && !isCurrent && !baseUrl.trim()) return;
    modelsLoading = true;
    try {
      const list = await listAiModels(connection());
      if (id === modelsRequest) models = list;
    } catch (e) {
      if (id === modelsRequest) modelsError = e instanceof Error ? e.message : String(e);
    } finally {
      if (id === modelsRequest) modelsLoading = false;
    }
  }

  async function loadUsage() {
    usage = null;
    if (status?.provider !== 'openrouter' || !status.has_key) return;
    try {
      usage = await getAiUsage();
    } catch {
      // Spend is a nicety; the connection test reports real problems.
    }
  }

  async function run(kind: NonNullable<typeof busy>, action: () => Promise<void>) {
    busy = kind;
    error = success = null;
    try {
      await action();
    } catch (e) {
      fail(e);
    } finally {
      busy = null;
    }
  }

  const connect = () => run('connect', async () => {
    code = '';
    login = await connectOpenRouter();
  });

  const submitCode = () => run('connect', async () => {
    if (!login || !code.trim()) return;
    const { state } = login;
    // The server accepts one attempt per login.
    login = null;
    showConnected(await exchangeOpenRouterCode(code.trim(), state));
  });

  function showConnected(result: OpenRouterResult) {
    apply(result.status);
    if (result.warning) error = `Your key is saved, but the test failed. ${result.warning}`;
    else success = 'Connected. The test title came back clean.';
  }

  const save = (e: SubmitEvent) => {
    e.preventDefault();
    void run('save', async () => {
      apply(await saveAiConnection(connection()));
      success = 'Connected. The test title came back clean.';
    });
  };

  const remove = () => {
    if (!confirm('Remove this AI connection and its key?')) return;
    void run('remove', async () => {
      apply(await removeAiConnection());
      success = status?.source === 'server'
        ? 'Removed. The settings from your server configuration are in use again.'
        : 'Removed.';
    });
  };

  function setOption(
    name: 'enabled' | 'clean_soundcloud' | 'clean_unmatched',
    input: HTMLInputElement,
  ) {
    void run('options', async () => {
      try {
        status = await updateAiOptions({ [name]: input.checked });
      } catch (e) {
        input.checked = !input.checked;
        throw e;
      }
    });
  }

  onMount(async () => {
    try {
      const finished = await finishOpenRouter();
      if (finished) {
        showConnected(finished);
        return;
      }
      apply(await getAiStatus());
    } catch (e) {
      fail(e);
      if (!status) {
        try {
          apply(await getAiStatus());
        } catch {
          // Already reporting the first problem.
        }
      }
    } finally {
      loading = false;
    }
  });
</script>

<div class="ai-page">
  <h1>AI</h1>

  {#if error}
    <div class="callout callout-error" role="alert" use:reveal>
      <i class="pxi pxi-square-alert" aria-hidden="true"></i>
      <span class="callout-text">{error}</span>
    </div>
  {/if}

  {#if loading}
    <p class="note loading"><i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Loading…</p>
  {:else if status}
    {#if status.last_error && status.enabled && !error}
      <div class="callout callout-error" role="status">
        <i class="pxi pxi-square-alert" aria-hidden="true"></i>
        <span class="callout-text">
          The last automatic cleanup didn't work, so those tracks kept their original titles.
          {status.last_error}
        </span>
      </div>
    {/if}

    <form class="settings" onsubmit={save}>
      <div class="row">
        <span class="label" id="provider-label">Provider</span>
        <div class="control">
          <div class="seg" role="radiogroup" aria-labelledby="provider-label" use:slideIndicator>
            {#each PROVIDERS as p}
              <button
                type="button"
                role="radio"
                class:active={provider === p.id}
                aria-checked={provider === p.id}
                disabled={busy !== null}
                onclick={() => pickProvider(p.id)}
              >{p.label}</button>
            {/each}
          </div>
          <p class="note">{providerNote}</p>
          {#if status.source === 'server'}
            <p class="note">These settings are set on the server. Saving here replaces them.</p>
          {/if}
        </div>
      </div>

      {#key provider}
        <div class="fields" in:fly={{ y: 6, duration: duration(180) }}>
          {#if showAccount}
            <div class="row" transition:slide={{ duration: duration(200) }}>
              <span class="label">Account</span>
              <div class="control">
                {#if login}
                  <ol class="steps">
                    <li><a class="link" href={login.url} target="_blank" rel="noopener">Open OpenRouter</a> and approve the key. It suggests a $5 spending limit, which you can change.</li>
                    <li>Copy the code it shows and paste it here within 10 minutes.</li>
                  </ol>
                  <label class="sr-only" for="ai-code">Code from OpenRouter</label>
                  <input
                    id="ai-code"
                    type="text"
                    placeholder="Code from OpenRouter"
                    bind:value={code}
                    onkeydown={(e) => {
                      if (e.key !== 'Enter') return;
                      e.preventDefault();
                      void submitCode();
                    }}
                    disabled={busy !== null}
                    autocomplete="off"
                    autocapitalize="off"
                    spellcheck="false"
                  />
                  <div class="actions">
                    <button type="button" class="btn-primary" disabled={busy !== null || !code.trim()} onclick={submitCode}>
                      {#if busy === 'connect'}<i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Connecting{:else}Finish connecting{/if}
                    </button>
                    <button type="button" class="btn-ghost" disabled={busy !== null} onclick={() => (login = null)}>Cancel</button>
                  </div>
                {:else}
                  <div class="actions">
                    <button
                      type="button"
                      class={apiKey.trim() ? 'btn-ghost' : 'btn-primary'}
                      disabled={busy !== null}
                      onclick={connect}
                    >
                      {#if busy === 'connect'}<i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Connecting{:else}Connect OpenRouter{/if}
                    </button>
                  </div>
                  <p class="note">OpenRouter suggests a $5 spending limit for the new key, which you can change.</p>
                {/if}
              </div>
            </div>
          {/if}

          {#if provider !== 'openrouter'}
            <div class="row">
              <label class="label" for="ai-address">Address</label>
              <div class="control">
                <input
                  id="ai-address"
                  type="url"
                  bind:value={baseUrl}
                  onchange={loadModels}
                  placeholder={provider === 'ollama' ? 'http://localhost:11434' : 'https://api.openai.com/v1'}
                  disabled={busy !== null}
                  autocomplete="off"
                  spellcheck="false"
                />
                {#if provider === 'custom' && baseUrl.trim()}
                  <span class="hint">Requests go to <span class="mono">{trimUrl(baseUrl)}/chat/completions</span></span>
                {/if}
              </div>
            </div>
          {/if}

          {#if showKey}
            <div class="row" transition:slide={{ duration: duration(200) }}>
              {#if keepsKey}
                <span class="label">API key</span>
              {:else}
                <label class="label" for="ai-key">API key{provider === 'custom' ? ' (optional)' : ''}</label>
              {/if}
              <div class="control">
                {#if keepsKey}
                  <div class="saved-key">
                    <span class="mono">•••••••• {status.key_hint ?? ''}</span>
                    <button type="button" class="btn-ghost" disabled={busy !== null} onclick={() => (editingKey = true)}>Replace</button>
                  </div>
                {:else}
                  <input
                    id="ai-key"
                    type="password"
                    bind:value={apiKey}
                    onchange={loadModels}
                    placeholder={provider === 'openrouter' ? 'Or paste a key you already have' : ''}
                    disabled={busy !== null}
                    autocomplete="off"
                    spellcheck="false"
                  />
                  {#if editingKey}
                    <div class="actions">
                      <button type="button" class="btn-ghost" disabled={busy !== null} onclick={() => { editingKey = false; apiKey = ''; }}>Keep the saved key</button>
                    </div>
                  {/if}
                  {#if isCurrent && !sameAddress && status.has_key}
                    <span class="hint">You changed the address, so enter the key for it.</span>
                  {/if}
                {/if}
              </div>
            </div>
          {/if}

          {#if usage && provider === 'openrouter' && keepsKey}
            <div class="row">
              <span class="label">This month</span>
              <div class="control">
                <p class="spend">
                  <strong>{dollars(usage.usage_monthly)}</strong> spent{#if usage.limit_remaining !== null}, <strong>{dollars(usage.limit_remaining)}</strong> left on this key{/if}
                </p>
              </div>
            </div>
          {/if}

          {#if !awaitingCode}
            <div class="row" transition:slide={{ duration: duration(200) }}>
              <span class="label" id="model-label">Model</span>
              <div class="control">
                <ModelPicker
                  bind:value={model}
                  {models}
                  recommended={provider === 'openrouter' ? status.default_model : undefined}
                  strict={provider === 'openrouter'}
                  disabled={busy !== null}
                  labelledby="model-label"
                />
                {#if modelHint}<span class="hint">{modelHint}</span>{/if}
              </div>
            </div>
          {/if}

          {#if showSave}
            <div class="row" transition:slide={{ duration: duration(200) }}>
              <span class="label"></span>
              <div class="control">
                <div class="actions">
                  <button type="submit" class="btn-primary" disabled={busy !== null || !canSave}>
                    {#if busy === 'save'}<i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Testing{:else}Test and save{/if}
                  </button>
                  {#if status.source === 'app'}
                    <button type="button" class="remove" disabled={busy !== null} onclick={remove}>
                      {#if busy === 'remove'}Removing{:else}Remove connection{/if}
                    </button>
                  {/if}
                </div>
                {#if success}
                  <p class="result" role="status" use:reveal>{success}</p>
                {/if}
                <p class="note">Only track titles, artist names, and track IDs are sent to the provider. Audio never is.</p>
              </div>
            </div>
          {:else if success}
            <div class="row">
              <span class="label"></span>
              <div class="control"><p class="result" role="status" use:reveal>{success}</p></div>
            </div>
          {/if}
        </div>
      {/key}
    </form>

    <section class="settings" aria-labelledby="options-heading">
      <h2 id="options-heading">Use AI for</h2>
      {#if !connected}
        <p class="note gate">Connect an account to use these.</p>
      {/if}
      <div class="options" class:off={!connected}>
        <label class="row option">
          <span class="label">
            <span class="option-name">Use AI</span>
            <span class="hint">Also used by the “Clean up title and artists” button when you edit a track.</span>
          </span>
          <input
            type="checkbox"
            role="switch"
            class="switch"
            checked={status.enabled}
            disabled={!connected || busy !== null}
            onchange={(e) => setOption('enabled', e.currentTarget)}
          />
        </label>
        <label class="row option">
          <span class="label">
            <span class="option-name">SoundCloud imports</span>
            <span class="hint">Tidies titles and artists while tracks are added.</span>
          </span>
          <input
            type="checkbox"
            role="switch"
            class="switch"
            checked={status.enabled && status.clean_soundcloud}
            disabled={!connected || !status.enabled || busy !== null}
            onchange={(e) => setOption('clean_soundcloud', e.currentTarget)}
          />
        </label>
        <label class="row option">
          <span class="label">
            <span class="option-name">Tracks that weren't recognized</span>
            <span class="hint">Cleans the title, then looks the track up again. For YouTube and local files.</span>
          </span>
          <input
            type="checkbox"
            role="switch"
            class="switch"
            checked={status.enabled && status.clean_unmatched}
            disabled={!connected || !status.enabled || busy !== null}
            onchange={(e) => setOption('clean_unmatched', e.currentTarget)}
          />
        </label>
      </div>
      <p class="after">
        <button type="button" class="link" onclick={onNavigateLog}>See what AI changed</button>
      </p>
    </section>
  {/if}
</div>

<style>
  .ai-page {
    width: 100%;
    max-width: calc(760px + 2 * var(--space-page, 32px));
    box-sizing: border-box;
    padding: var(--space-page);
    display: flex;
    flex-direction: column;
    gap: 24px;
  }
  h1 {
    margin: 0;
    font-size: 28px;
    font-weight: 600;
    line-height: 1.1;
    letter-spacing: -0.035em;
  }
  @media (min-width: 768px) {
    h1 { font-size: 32px; }
  }
  h2 {
    margin: 0 0 4px;
    font-size: 16px;
    line-height: 1.35;
  }

  /* Settings: a label on the left, its control on the right, hairlines between. */
  .row {
    display: grid;
    grid-template-columns: 190px minmax(0, 1fr);
    gap: 8px 24px;
    align-items: start;
    padding: 16px 0;
    border-top: 1px solid var(--border-soft);
  }
  .settings > .row:first-child { border-top: 0; }
  .label {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding-top: 10px;
    font-size: 14px;
    font-weight: 500;
    color: var(--text-bright);
  }
  .control {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    min-width: 0;
  }
  .control > input { align-self: stretch; }
  .control > :global(.picker) { align-self: stretch; }

  /* One choice of three, with the selection sliding between them. */
  .seg {
    display: inline-flex;
    padding: 2px;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-control);
  }
  .seg button {
    position: relative;
    isolation: isolate;
    min-height: 36px;
    padding: 0 14px;
    border: 0;
    border-radius: calc(var(--radius-control) - 2px);
    background: none;
    color: var(--muted);
    font-family: inherit;
    font-size: 14px;
    font-weight: 500;
    cursor: pointer;
  }
  .seg button:hover:not(.active):not(:disabled) { color: var(--text-bright); }
  .seg button.active { color: var(--text-bright); }
  .seg button.active::after {
    content: '';
    position: absolute;
    inset: 0;
    z-index: -1;
    border-radius: inherit;
    background: var(--surface-2);
  }
  .seg button:disabled { cursor: default; }
  .seg button:disabled:not(.active) { opacity: 0.5; }
  @media (forced-colors: active) {
    .seg button.active { outline: 2px solid Highlight; }
  }

  .note,
  .hint,
  .result {
    margin: 0;
    max-width: 62ch;
    font-size: 13px;
    line-height: 1.45;
    color: var(--muted);
    overflow-wrap: anywhere;
  }
  .hint { display: block; }
  .result { color: var(--text); }
  .loading { display: flex; align-items: center; gap: 8px; font-size: 14px; }
  .callout-text { min-width: 0; overflow-wrap: anywhere; }

  .steps {
    margin: 0;
    padding: 8px 0 0 20px;
    font-size: 14px;
    line-height: 1.5;
    color: var(--muted);
  }
  .saved-key {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 40px;
    font-size: 14px;
  }
  .spend {
    margin: 0;
    padding-top: 10px;
    font-size: 14px;
    font-variant-numeric: tabular-nums;
    color: var(--muted);
  }
  .spend strong { font-weight: 600; color: var(--text-bright); }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
  }
  .remove {
    padding: 0 4px;
    min-height: 36px;
    border: 0;
    background: none;
    color: var(--muted);
    font-family: inherit;
    font-size: 13px;
    font-weight: 500;
    cursor: pointer;
  }
  .remove:hover:not(:disabled) { color: var(--error); }
  .remove:disabled { opacity: 0.5; cursor: default; }

  .link {
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent);
    font: inherit;
    text-decoration: underline;
    cursor: pointer;
  }
  .after { margin: 12px 0 0; font-size: 14px; }
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  /* Options wait quietly until there is a connection to use them with. */
  .options { transition: opacity var(--motion-normal) var(--ease-out); }
  .options.off { opacity: 0.5; }
  .gate { margin: 0 0 4px; }
  .option { align-items: center; cursor: pointer; grid-template-columns: minmax(0, 1fr) auto; }
  .option .label { padding-top: 0; }
  .option-name { font-size: 14px; font-weight: 500; color: var(--text-bright); }
  .option:has(.switch:disabled) { cursor: default; }

  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .row { grid-template-columns: minmax(0, 1fr); gap: 4px; padding: 14px 0; }
    .label { padding-top: 0; }
    .row > .label:empty { display: none; }
    .option { grid-template-columns: minmax(0, 1fr) auto; gap: 16px; min-height: 56px; }
    .seg { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); align-self: stretch; }
    .seg button { min-height: 44px; padding: 0 6px; }
    .actions > button { min-height: 44px; }
    .actions > .btn-primary,
    .actions > .btn-ghost { flex: 1 1 auto; }
    .remove { flex: 0 0 auto; }
  }
</style>
