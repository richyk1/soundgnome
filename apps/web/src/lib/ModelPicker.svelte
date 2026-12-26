<script lang="ts">
  // Searchable model list. With `strict`, only listed models can be chosen;
  // otherwise whatever is typed counts, for servers that list incompletely.
  import { tick } from 'svelte';
  import { modelPrice, type AiModelDto } from './ai';

  interface Props {
    value: string;
    models: AiModelDto[];
    /** Listed first and marked as recommended. */
    recommended?: string;
    strict?: boolean;
    disabled?: boolean;
    labelledby: string;
  }
  let {
    value = $bindable(),
    models,
    recommended,
    strict = false,
    disabled = false,
    labelledby,
  }: Props = $props();

  let open = $state(false);
  /** Text typed since opening; `null` until then, so opening shows every model. */
  let query: string | null = $state(null);
  let active = $state(0);
  let input: HTMLInputElement;
  let list: HTMLUListElement | undefined = $state();

  const selected = $derived(models.find((m) => m.id === value));
  const shown = $derived(query ?? selected?.name ?? value);

  const normalize = (text: string) => text.toLowerCase().replace(/[-_/:~\s]+/g, ' ').trim();
  const isLatest = (m: AiModelDto) => m.id.startsWith('~');

  function rank(m: AiModelDto): number {
    if (m.id === recommended) return 0;
    return isLatest(m) && !m.id.includes(':') ? 1 : 2;
  }

  // The server sends newest first and the sort is stable, so ties stay that way.
  const ordered = $derived(
    models
      .map((m) => ({ m, text: normalize(`${m.name ?? ''} ${m.id}`) }))
      .sort((a, b) => rank(a.m) - rank(b.m)),
  );
  const matches = $derived.by(() => {
    const words = normalize(query ?? '').split(' ');
    return ordered.filter(({ text }) => words.every((w) => text.includes(w))).map(({ m }) => m);
  });

  function added(m: AiModelDto): string {
    return new Date(m.created! * 1000).toLocaleDateString(undefined, {
      day: 'numeric', month: 'short', year: 'numeric',
    });
  }

  function price(m: AiModelDto): string {
    if (m.input_price === 0 && m.output_price === 0) return 'Free';
    if (m.input_price !== null && m.output_price !== null) {
      return `${modelPrice(m.input_price)} in, ${modelPrice(m.output_price)} out`;
    }
    return '';
  }

  /** How the model changes over time. */
  function note(m: AiModelDto): string {
    if (isLatest(m)) return 'updates automatically';
    return m.created ? `added ${added(m)}` : '';
  }

  async function reveal(block: ScrollLogicalPosition = 'nearest') {
    await tick();
    list?.children[active]?.scrollIntoView({ block });
  }

  async function show() {
    if (open || disabled || models.length === 0) return;
    open = true;
    active = Math.max(0, matches.findIndex((m) => m.id === value));
    input.select();
    await reveal();
  }

  function close() {
    open = false;
    query = null;
  }

  function pick(m: AiModelDto) {
    value = m.id;
    close();
  }

  function typed(text: string) {
    query = text;
    active = 0;
    if (!strict || models.length === 0) value = text;
    if (models.length > 0) open = true;
    if (list) list.scrollTop = 0;
  }

  function keydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      if (!open) return void show();
      const step = e.key === 'ArrowDown' ? 1 : -1;
      active = Math.min(Math.max(active + step, 0), Math.max(matches.length - 1, 0));
      void reveal();
    } else if (e.key === 'Enter' && open) {
      e.preventDefault();
      if (matches[active]) pick(matches[active]);
      else if (!strict) close();
    } else if (e.key === 'Escape' && open) {
      e.preventDefault();
      e.stopPropagation();
      close();
    }
  }
</script>

<div class="picker">
  <input
    bind:this={input}
    type="text"
    role="combobox"
    aria-labelledby={labelledby}
    aria-expanded={open}
    aria-controls="model-options"
    aria-autocomplete="list"
    aria-activedescendant={open && matches[active] ? `model-option-${active}` : undefined}
    value={shown}
    placeholder={models.length > 0 ? 'Search models' : 'Type a model name'}
    {disabled}
    autocomplete="off"
    autocapitalize="off"
    spellcheck="false"
    onfocus={show}
    onclick={show}
    onblur={close}
    oninput={(e) => typed(e.currentTarget.value)}
    onkeydown={keydown}
  />
  {#if open}
    <!-- Keep focus in the field, so a press doesn't close the list first. -->
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <ul id="model-options" class="menu-pop" role="listbox" aria-label="Models" bind:this={list} onmousedown={(e) => e.preventDefault()}>
      {#each matches as m, i (m.id)}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <li
          id="model-option-{i}"
          role="option"
          aria-selected={m.id === value}
          class:active={i === active}
          onclick={() => pick(m)}
        >
          <span class="main">
            <span class="name">
              {m.name ?? m.id}
              {#if m.id === recommended}<span class="badge">Recommended</span>{/if}
            </span>
            {#if price(m)}<span class="price">{price(m)}</span>{/if}
          </span>
          {#if m.name || note(m)}
            <span class="extra">
              {#if m.name}<span class="id">{m.id}</span>{/if}
              {note(m)}
            </span>
          {/if}
        </li>
      {:else}
        <li class="empty" role="presentation">
          {strict ? 'No model matches.' : 'Not in the list. It will be used as typed.'}
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .picker { position: relative; }
  .picker input { width: 100%; box-sizing: border-box; }
  ul {
    position: absolute;
    z-index: 20;
    top: calc(100% + 4px);
    left: 0;
    right: 0;
    max-height: min(340px, 45vh);
    margin: 0;
    padding: 4px;
    overflow-y: auto;
    overscroll-behavior: contain;
    list-style: none;
    transform-origin: top;
    border: 1px solid var(--float-border);
    border-radius: var(--radius-control);
    background: var(--float);
    box-shadow: var(--float-shadow);
  }
  li {
    display: flex;
    flex-direction: column;
    gap: 1px;
    padding: 8px 10px;
    border-radius: 4px;
    cursor: pointer;
    overflow-wrap: anywhere;
  }
  li[aria-selected='true'] { background: var(--accent-muted); }
  li.active { background: var(--surface-2); }
  @media (hover: hover) {
    li:not(.empty):hover { background: var(--surface-2); }
  }
  .main {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: 0 12px;
  }
  .name { font-size: 14px; font-weight: 500; color: var(--text-bright); }
  .badge { margin-left: 8px; font-size: 13px; font-weight: 400; color: var(--muted); }
  .price { font-size: 13px; font-variant-numeric: tabular-nums; color: var(--muted); }
  .extra {
    overflow: hidden;
    font-size: 12px;
    color: var(--muted-2);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .id { margin-right: 8px; font-family: var(--font-mono); }
  .empty { cursor: default; font-size: 14px; color: var(--muted); }
</style>
