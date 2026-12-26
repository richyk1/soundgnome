<script lang="ts">
  import Dialog from './Dialog.svelte';
  import { THEMES, setThemePreference, theme, type Theme, type ThemePreference } from './theme.svelte';

  interface Props {
    open: boolean;
    onClose: () => void;
  }
  let { open, onClose }: Props = $props();

  /** What each theme looks like: its page, raised surface, text and accent colours. */
  const LOOK: Record<Theme, { bg: string; surface: string; text: string; accent: string }> = {
    dark: { bg: '#000000', surface: '#19191b', text: '#ededed', accent: '#a86af4' },
    light: { bg: '#ffffff', surface: '#ebebeb', text: '#171717', accent: '#7438dc' },
    nord: { bg: '#2e3440', surface: '#434c5e', text: '#e5e9f0', accent: '#88c0d0' },
    poimandres: { bg: '#1b1e28', surface: '#303340', text: '#e4f0fb', accent: '#5de4c7' },
    'github-legacy': { bg: '#ffffff', surface: '#e1e4e8', text: '#24292e', accent: '#0366d6' },
    discord: { bg: '#313338', surface: '#404249', text: '#dbdee1', accent: '#949cf7' },
    spotify: { bg: '#121212', surface: '#282828', text: '#f0f0f0', accent: '#1db954' },
    'soundcloud-dark': { bg: '#111111', surface: '#2b2b2b', text: '#f2f2f2', accent: '#ff5500' },
  };

  let fading: number | undefined;

  /** Colours change through a short crossfade instead of one hard swap. */
  function pick(pref: ThemePreference) {
    if (pref === theme.preference) return;
    const root = document.documentElement;
    window.clearTimeout(fading);
    root.classList.add('theme-fading');
    setThemePreference(pref);
    fading = window.setTimeout(() => root.classList.remove('theme-fading'), 260);
  }
</script>

{#snippet preview(look: { bg: string; surface: string; text: string; accent: string })}
  <span class="preview" style:background={look.bg} aria-hidden="true">
    <span class="line" style:background={look.text}></span>
    <span class="line short" style:background={look.accent}></span>
    <span class="block" style:background={look.surface}></span>
  </span>
{/snippet}

<Dialog {open} {onClose} title="Theme" width={520}>
  <div class="tiles" role="group" aria-label="Theme">
    <button
      type="button"
      class="tile"
      class:active={theme.preference === 'auto'}
      aria-pressed={theme.preference === 'auto'}
      onclick={() => pick('auto')}
    >
      <span class="preview split" aria-hidden="true">
        <span class="half" style:background={LOOK.light.bg}>
          <span class="line" style:background={LOOK.light.text}></span>
          <span class="line short" style:background={LOOK.light.accent}></span>
          <span class="block" style:background={LOOK.light.surface}></span>
        </span>
        <span class="half" style:background={LOOK.dark.bg}>
          <span class="line" style:background={LOOK.dark.text}></span>
          <span class="line short" style:background={LOOK.dark.accent}></span>
          <span class="block" style:background={LOOK.dark.surface}></span>
        </span>
      </span>
      <span class="name">Auto</span>
      <span class="sub">Light 7am to 7pm</span>
    </button>

    {#each THEMES as item}
      <button
        type="button"
        class="tile"
        class:active={theme.preference === item.id}
        aria-pressed={theme.preference === item.id}
        onclick={() => pick(item.id)}
      >
        {@render preview(LOOK[item.id])}
        <span class="name">{item.label}</span>
      </button>
    {/each}
  </div>
</Dialog>

<style>
  .tiles {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 20px 16px;
    padding-top: 12px;
  }
  @media (min-width: 480px) {
    .tiles { grid-template-columns: repeat(3, minmax(0, 1fr)); }
  }

  .tile {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--text-bright);
    font-family: inherit;
    text-align: left;
    cursor: pointer;
  }
  .name { margin-top: 6px; font-size: 14px; font-weight: 500; line-height: 1.3; }
  .sub { font-size: 13px; line-height: 1.3; color: var(--muted); }

  .preview {
    position: relative;
    display: block;
    width: 100%;
    height: 56px;
    overflow: hidden;
    border: 1px solid var(--border-heavy);
    border-radius: var(--radius-control);
    transition: box-shadow var(--motion-fast) var(--ease-out);
  }
  .tile:hover .preview { border-color: var(--muted-2); }
  .tile.active .preview {
    box-shadow: 0 0 0 2px var(--float), 0 0 0 4px var(--accent);
  }
  .tile:focus-visible { outline: none; }
  .tile:focus-visible .preview { outline: 2px solid var(--accent); outline-offset: 4px; }
  @media (forced-colors: active) {
    .tile.active .preview { outline: 2px solid Highlight; outline-offset: 2px; }
  }

  /* A miniature page: a line of text, a line of accent, a raised block. */
  .split { display: flex; }
  .half { position: relative; flex: 1; }
  .line,
  .block { position: absolute; display: block; border-radius: 2px; }
  .line { top: 10px; left: 10px; width: 45%; height: 4px; }
  .line.short { top: 19px; width: 25%; }
  .block { right: 10px; bottom: 8px; left: 10px; height: 14px; }
  .half .line,
  .half .block { left: 8px; }
  .half .line { width: 55%; }
  .half .line.short { width: 30%; }
  .half .block { right: 0; left: 8px; }
  .half:last-child .block { right: 8px; }

  /* Theme change: colours cross-fade rather than snap. */
  :global(:root.theme-fading),
  :global(:root.theme-fading *),
  :global(:root.theme-fading *::before),
  :global(:root.theme-fading *::after) {
    transition:
      background-color var(--motion-normal) var(--ease-out),
      border-color var(--motion-normal) var(--ease-out),
      color var(--motion-normal) var(--ease-out),
      fill var(--motion-normal) var(--ease-out),
      stroke var(--motion-normal) var(--ease-out) !important;
  }
</style>
