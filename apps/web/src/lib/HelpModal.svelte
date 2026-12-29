<script lang="ts">
  import Dialog from './Dialog.svelte';
  import { canInstall, install, startInstall } from './install.svelte';

  interface Props {
    open: boolean;
    version: string;
    onClose: () => void;
  }
  let { open, version, onClose }: Props = $props();

  const PAGES: [string, string][] = [
    ['Artists, Albums, Tracks, Playlists', 'Browse and edit your library. Select several artists or albums to merge them.'],
    ['Liked', 'Tracks you liked or disliked.'],
    ['Download', 'Paste a link to a track, album or playlist.'],
    ['Add music', 'Upload tracks from this device, or add files already on the server.'],
    ['Data quality', 'One question per card: matches to confirm, duplicates to merge and leftovers to clear. Swipe right for yes, left for no.'],
    ['Activity', 'Downloads and playlist syncs in progress.'],
    ['AI', 'Optional cleanup of messy titles and artist names.'],
    ['Tools', 'Connected accounts, automatic sync and storage.'],
  ];

  const SHORTCUTS: { heading: string; keys: [string, string][] }[] = [
    {
      heading: 'Library',
      keys: [
        ['S', 'Search'],
        ['E', 'Edit the item under the pointer'],
        ['Backspace', 'Go up one level'],
        ['Shift + click', 'Select an artist or album to merge'],
        ['M', 'Merge the selected items'],
        ['Esc', 'Clear the selection'],
      ],
    },
    {
      heading: 'Data quality',
      keys: [
        ['Right arrow', 'Yes'],
        ['Left arrow', 'No'],
        ['Down arrow', 'Later'],
        ['Up arrow', 'Remove the track and its file, or every copy of it'],
        ['Z', 'Undo'],
        ['E', 'Edit the track, or see all options'],
      ],
    },
    {
      heading: 'Edit window',
      keys: [
        ['Enter', 'Save'],
        ['Esc', 'Cancel'],
      ],
    },
    {
      heading: 'Anywhere',
      keys: [
        ['Space', 'Play or pause'],
        ['L', 'Like the track that is playing, or take the like back'],
        ['D', 'Dislike the track that is playing, or take the dislike back'],
        ['Delete', 'Delete the track that is playing and its file, except on Data quality'],
        ['?', 'Open or close help'],
      ],
    },
  ];
</script>

<Dialog {open} {onClose} title="Help" width={560}>
  <section>
    <h3>Pages</h3>
    <dl class="rows">
      {#each PAGES as [name, text]}
        <div class="row">
          <dt>{name}</dt>
          <dd>{text}</dd>
        </div>
      {/each}
    </dl>
  </section>

  <section>
    <h3>Keyboard shortcuts</h3>
    {#each SHORTCUTS as group}
      <h4>{group.heading}</h4>
      <dl class="rows">
        {#each group.keys as [key, text]}
          <div class="row keys">
            <dt><kbd>{key}</kbd></dt>
            <dd>{text}</dd>
          </div>
        {/each}
      </dl>
    {/each}
  </section>

  {#if canInstall()}
    <section>
      <h3>Install</h3>
      <div class="row install-row">
        <span>Add Soundgnome to your {install.ios ? 'home screen' : 'device'} to open it like an app.</span>
        <button type="button" class="btn-secondary" onclick={startInstall}>Install app</button>
      </div>
      {#if install.iosHint}
        <p class="ios-hint">In Safari, tap Share, then Add to Home Screen.</p>
      {/if}
    </section>
  {/if}

  <footer>
    <span>Soundgnome{version ? ` ${version}` : ''}</span>
    <a href="/swagger" target="_blank" rel="noopener noreferrer">API docs</a>
  </footer>
</Dialog>

<style>
  section { margin-top: 20px; }
  h3 {
    margin: 0 0 4px;
    font-size: 16px;
    line-height: 1.35;
  }
  h4 {
    margin: 16px 0 0;
    font-family: var(--font-body);
    font-size: 13px;
    font-weight: 500;
    letter-spacing: 0;
    color: var(--muted);
  }

  .rows { margin: 0; }
  .row {
    display: grid;
    grid-template-columns: minmax(0, 8.5rem) minmax(0, 1fr);
    gap: 4px 20px;
    padding: 8px 0;
    border-bottom: 1px solid var(--border-soft);
    font-size: 14px;
    line-height: 1.45;
  }
  .row:last-child { border-bottom: 0; }
  dt { font-weight: 500; color: var(--text-bright); overflow-wrap: anywhere; }
  dd { margin: 0; color: var(--muted); }
  .keys { padding: 6px 0; align-items: center; }

  kbd {
    display: inline-block;
    min-width: 22px;
    padding: 1px 6px;
    border: 1px solid var(--border-strong);
    border-radius: 4px;
    background: var(--surface);
    color: var(--text-bright);
    font-family: var(--font-mono);
    font-size: 12px;
    line-height: 18px;
    text-align: center;
  }

  .install-row {
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    color: var(--muted);
  }
  .ios-hint { margin: 0; font-size: 13px; color: var(--muted); }

  footer {
    display: flex;
    justify-content: space-between;
    gap: 16px;
    margin-top: 24px;
    font-size: 13px;
    color: var(--muted-2);
    font-variant-numeric: tabular-nums;
  }
  footer a { color: var(--muted); }
  footer a:hover { color: var(--text-bright); }

  @media (max-width: 480px) {
    .row { grid-template-columns: minmax(0, 1fr); }
    .install-row { grid-template-columns: minmax(0, 1fr) auto; }
    .keys { grid-template-columns: 6.5rem minmax(0, 1fr); }
  }
</style>
