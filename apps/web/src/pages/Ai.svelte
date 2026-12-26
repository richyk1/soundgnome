<script lang="ts">
  import { onMount } from 'svelte';
  import {
    connectOpenRouter,
    exchangeOpenRouterCode,
    finishOpenRouter,
    getAiStatus,
    getAiUsage,
    listAiModels,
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
    { id: 'openrouter', label: 'OpenRouter', note: 'One account for many models. You pay OpenRouter for what you use.' },
    { id: 'custom', label: 'Other server', note: 'Any service or proxy that works like the OpenAI API, such as OpenAI or LiteLLM.' },
    { id: 'ollama', label: 'Ollama', note: 'Models running on your own hardware. No key needed.' },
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
  const providerNote = $derived(PROVIDERS.find((p) => p.id === provider)?.note);

  function trimUrl(url: string): string {
    return url.trim().replace(/\/+$/, '');
  }

  function price(value: number): string {
    return `$${value.toFixed(2)}`;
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
    else success = 'OpenRouter is connected. The test title came back clean.';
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
  <header class="page-header">
    <h1>AI</h1>
    <p class="lede">
      Cleans up messy titles and artist names, like “Artist - Song (Official Video) [FREE DL]”.
      Everything else works without it.
    </p>
  </header>

  {#if error}
    <div class="callout callout-error" role="alert">
      <i class="pxi pxi-square-alert" aria-hidden="true"></i>
      <span class="callout-text">{error}</span>
    </div>
  {/if}
  {#if success}
    <div class="callout callout-success" role="status">
      <i class="pxi pxi-check" aria-hidden="true"></i>
      <span class="callout-text">{success}</span>
    </div>
  {/if}

  {#if loading}
    <p class="note loading"><i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Loading…</p>
  {:else if status}
    {#if status.last_error && status.enabled && !error}
      <div class="callout callout-error" role="status">
        <i class="pxi pxi-square-alert" aria-hidden="true"></i>
        <span class="callout-text">
          The last automatic cleanup didn't work, so those songs kept their original titles.
          {status.last_error}
        </span>
      </div>
    {/if}

    <form class="panel" onsubmit={save}>
      <div class="panel-head">
        <h2>Provider</h2>
        <span class="tag" class:tag-success={connected && status.enabled}>
          {!connected ? 'Not connected' : status.enabled ? 'On' : 'Off'}
        </span>
      </div>

      {#if status.source === 'server'}
        <p class="note">
          These settings come from your server configuration. Saving here replaces them.
        </p>
      {/if}

      <div class="choices" role="radiogroup" aria-label="Provider">
        {#each PROVIDERS as p}
          <button
            type="button"
            role="radio"
            class="choice"
            class:active={provider === p.id}
            aria-checked={provider === p.id}
            disabled={busy !== null}
            onclick={() => pickProvider(p.id)}
          >{p.label}</button>
        {/each}
      </div>
      <p class="note">{providerNote}</p>

      {#if provider === 'openrouter' && !keepsKey}
        {#if login}
          <ol class="steps">
            <li><a class="link" href={login.url} target="_blank" rel="noopener">Open OpenRouter</a> and approve the key. It suggests a $5 spending limit, which you can change.</li>
            <li>Copy the code it shows and paste it here within 10 minutes.</li>
          </ol>
          <label class="field">
            <span class="label">Code from OpenRouter</span>
            <input
              type="text"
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
          </label>
          <div class="actions">
            <button type="button" class="btn-accent" disabled={busy !== null || !code.trim()} onclick={submitCode}>
              <i class="pxi pxi-check" aria-hidden="true"></i>Finish connecting
            </button>
            <button type="button" class="btn-ghost" disabled={busy !== null} onclick={() => (login = null)}>Cancel</button>
          </div>
          <p class="note">Or paste a key you already have:</p>
        {:else}
          <div class="actions">
            <button type="button" class="btn-accent" disabled={busy !== null} onclick={connect}>
              {#if busy === 'connect'}<i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Connecting{:else}<i class="pxi pxi-link" aria-hidden="true"></i>Connect OpenRouter{/if}
            </button>
          </div>
          <p class="note">
            OpenRouter creates a key for this app and suggests a $5 spending limit, which you can change.
            Or paste a key you already have:
          </p>
        {/if}
      {/if}

      {#if provider !== 'openrouter'}
        <label class="field">
          <span class="label">Address</span>
          <input
            type="url"
            bind:value={baseUrl}
            onchange={loadModels}
            placeholder={provider === 'ollama' ? 'http://localhost:11434' : 'https://api.openai.com/v1'}
            disabled={busy !== null}
            autocomplete="off"
            spellcheck="false"
          />
          {#if provider === 'custom' && baseUrl.trim()}
            <span class="hint mono">Requests go to {trimUrl(baseUrl)}/chat/completions</span>
          {/if}
        </label>
      {/if}

      {#if provider !== 'ollama'}
        {#if keepsKey}
          <div class="field">
            <span class="label">API key</span>
            <div class="saved-key">
              <span class="mono">•••••••• {status.key_hint ?? ''}</span>
              <button type="button" class="btn-ghost" disabled={busy !== null} onclick={() => (editingKey = true)}>Replace</button>
            </div>
          </div>
        {:else}
          <label class="field">
            <span class="label">API key{provider === 'custom' ? ' (if the server needs one)' : ''}</span>
            <input
              type="password"
              bind:value={apiKey}
              onchange={loadModels}
              placeholder={provider === 'openrouter' ? 'sk-or-v1-…' : ''}
              disabled={busy !== null}
              autocomplete="off"
              spellcheck="false"
            />
            {#if isCurrent && !sameAddress && status.has_key}
              <span class="hint">You changed the address, so enter the key for it.</span>
            {/if}
          </label>
        {/if}
      {/if}

      <label class="field">
        <span class="label">Model</span>
        <input
          type="text"
          list="ai-models"
          bind:value={model}
          placeholder="Choose or type a model"
          disabled={busy !== null}
          autocomplete="off"
          autocapitalize="off"
          spellcheck="false"
        />
        <datalist id="ai-models">
          {#each models as m (m.id)}
            <option value={m.id}>{m.input_price !== null ? `${price(m.input_price)} per million tokens` : ''}</option>
          {/each}
        </datalist>
        <span class="hint">
          {#if modelsLoading}
            Loading models…
          {:else if chosen && chosen.input_price !== null && chosen.output_price !== null}
            {price(chosen.input_price)} in, {price(chosen.output_price)} out per million tokens.
          {:else if models.length > 0 && model.trim() && !chosen}
            Not in this provider's list. Check the name, or clear the field to see the choices.
          {:else if models.length > 0}
            {models.length} models available. Clear the field to see them.
          {:else if modelsError}
            Couldn't list models. {modelsError} You can still type a name.
          {/if}
        </span>
      </label>

      <div class="actions">
        <button type="submit" class="btn-accent" disabled={busy !== null || !canSave}>
          {#if busy === 'save'}<i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Testing{:else}<i class="pxi pxi-check" aria-hidden="true"></i>Test and save{/if}
        </button>
        {#if status.source === 'app'}
          <button type="button" class="btn-danger" disabled={busy !== null} onclick={remove}>
            {#if busy === 'remove'}<i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Removing{:else}<i class="pxi pxi-trash" aria-hidden="true"></i>Remove{/if}
          </button>
        {/if}
      </div>

      {#if usage && provider === 'openrouter'}
        <p class="note">
          Spent this month: <strong class="mono">{price(usage.usage_monthly)}</strong>{#if usage.limit_remaining !== null}, with <strong class="mono">{price(usage.limit_remaining)}</strong> left on this key{/if}
        </p>
      {/if}
    </form>

    <section class="panel" class:muted={!connected}>
      <h2>Use AI for</h2>
      <label class="option">
        <input
          type="checkbox"
          checked={status.enabled}
          disabled={!connected || busy !== null}
          onchange={(e) => setOption('enabled', e.currentTarget)}
        />
        <span>
          <span class="option-name">Turn on AI</span>
          <span class="hint">Also controls the “Clean title &amp; artists with AI” button when you edit a song.</span>
        </span>
      </label>
      <label class="option">
        <input
          type="checkbox"
          checked={status.clean_soundcloud}
          disabled={!connected || !status.enabled || busy !== null}
          onchange={(e) => setOption('clean_soundcloud', e.currentTarget)}
        />
        <span>
          <span class="option-name">Clean up SoundCloud imports</span>
          <span class="hint">Tidies titles and artists while songs are added.</span>
        </span>
      </label>
      <label class="option">
        <input
          type="checkbox"
          checked={status.clean_unmatched}
          disabled={!connected || !status.enabled || busy !== null}
          onchange={(e) => setOption('clean_unmatched', e.currentTarget)}
        />
        <span>
          <span class="option-name">Retry songs that weren't recognized</span>
          <span class="hint">Cleans the title, then looks the song up again. For YouTube and local files.</span>
        </span>
      </label>
      <p class="note">
        If AI is unavailable, songs still download and keep their original titles.
        <button type="button" class="link" onclick={onNavigateLog}>See what AI changed</button> in Data Quality, under Cleanup.
      </p>
    </section>

    <p class="note privacy">
      Only song titles, artist names, and track IDs are sent to the provider. Audio never is.
      Your key stays on your server and is never shown again after you save it.
    </p>
  {/if}
</div>

<style>
  .ai-page {
    width: 100%;
    max-width: calc(880px + 2 * var(--space-page, 32px));
    box-sizing: border-box;
    padding: var(--space-page);
    display: flex;
    flex-direction: column;
    gap: 20px;
  }
  .page-header {
    flex-direction: column;
    align-items: flex-start;
    justify-content: flex-start;
    gap: 6px;
    margin: 0;
  }
  .lede {
    margin: 0;
    max-width: 64ch;
    font-size: 14px;
    line-height: 1.5;
    color: var(--muted);
  }

  .steps {
    margin: 0;
    padding-left: 20px;
    font-size: 14px;
    line-height: 1.6;
    color: var(--muted);
  }

  .panel {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 20px;
    border: 1px solid var(--border);
    border-radius: var(--radius-card);
  }
  .panel-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }
  h2 {
    margin: 0;
    font-size: 16px;
    line-height: 1.35;
  }
  .tag {
    display: inline-flex;
    align-items: center;
    flex-shrink: 0;
    min-height: 20px;
    padding: 0 6px;
    border: 1px solid var(--border-strong);
    border-radius: 4px;
    color: var(--muted);
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 500;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    white-space: nowrap;
  }
  .tag-success {
    border-color: color-mix(in srgb, var(--success) 40%, transparent);
    background: color-mix(in srgb, var(--success) 12%, transparent);
    color: var(--success);
  }

  .choices {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px;
  }
  .choice {
    min-height: 44px;
    padding: 0 12px;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--muted);
    font-family: inherit;
    font-size: 14px;
    font-weight: 500;
    cursor: pointer;
  }
  .choice:hover:not(.active):not(:disabled) { background: var(--surface-2); color: var(--text-bright); }
  .choice.active {
    border-color: var(--accent);
    background: var(--accent-muted);
    color: var(--text-bright);
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .label {
    font-size: 13px;
    font-weight: 500;
    color: var(--text);
  }
  .hint {
    display: block;
    min-height: 1.45em;
    font-size: 12px;
    line-height: 1.45;
    color: var(--muted-2);
    overflow-wrap: anywhere;
  }
  .saved-key {
    display: flex;
    align-items: center;
    gap: 12px;
    font-size: 14px;
  }

  .note {
    margin: 0;
    max-width: 68ch;
    font-size: 14px;
    line-height: 1.5;
    color: var(--muted);
  }
  .note strong { font-weight: 600; color: var(--text-bright); }
  .privacy { font-size: 13px; }
  .loading { display: flex; align-items: center; gap: 8px; }
  .callout-text { min-width: 0; overflow-wrap: anywhere; }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .option {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    cursor: pointer;
  }
  .option input {
    flex-shrink: 0;
    width: 16px;
    height: 16px;
    margin: 2px 0 0;
    accent-color: var(--accent);
  }
  .option:has(input:disabled) { cursor: default; opacity: 0.6; }
  .option-name { font-size: 14px; color: var(--text); }
  .muted h2 { color: var(--muted); }

  .link {
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent);
    font: inherit;
    text-decoration: underline;
    cursor: pointer;
  }

  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .panel { padding: 16px; }
    .actions > button { flex: 1 1 auto; min-height: 44px; }
  }
</style>
