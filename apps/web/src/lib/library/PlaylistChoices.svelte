<script lang="ts">
  // Every playlist of the connected accounts, by platform. Nothing syncs until its
  // switch is on.
  import { onMount } from 'svelte';
  import { getAccountPlaylists, type PlaylistGroupDto, type PlaylistChoiceDto } from '../api';
  import YoutubeMusicConnect from '../YoutubeMusicConnect.svelte';
  import LoadError from './LoadError.svelte';
  import PlaylistRow from './PlaylistRow.svelte';
  import { openFromCard } from './morph';
  import { platformLabel } from './platform';
  import { isActive } from './playlistSync';
  import { lib } from './store.svelte';

  let groups: PlaylistGroupDto[] = $state([]);
  let loading = $state(true);
  let failed = $state(false);
  let search = $state('');
  let root: HTMLElement | undefined = $state();

  const active = $derived(groups.some((g) => g.playlists.some((p) => isActive(p.sync))));
  const term = $derived(search.trim().toLowerCase());
  const shown = $derived(
    groups
      .map((g) => ({ ...g, playlists: term ? g.playlists.filter((p) => `${p.name} ${p.owner ?? ''}`.toLowerCase().includes(term)) : g.playlists }))
      .filter((g) => !term || g.playlists.length > 0),
  );

  async function load(refresh = false) {
    try {
      groups = await getAccountPlaylists(refresh);
      failed = false;
    } catch {
      // A missed round while something syncs is not worth an error.
      failed = groups.length === 0;
    } finally {
      loading = false;
    }
  }

  // The Refresh button above also asks the platforms for new playlists.
  $effect(() => { if (lib.refreshing) void load(true); });

  onMount(() => {
    void load();
    const timer = setInterval(() => { if (active && !document.hidden && root?.offsetParent) void load(); }, 2500);
    return () => clearInterval(timer);
  });

  // Own ones first, then what was saved from others, as the platforms list them.
  const isYoutubeMusic = (g: PlaylistGroupDto) => g.platform.toLowerCase() === 'youtubemusic';

  function parts(g: PlaylistGroupDto): { label: string; list: PlaylistChoiceDto[] }[] {
    if (g.account !== 'listed') return [{ label: '', list: g.playlists }];
    return [
      { label: 'Yours', list: g.playlists.filter((p) => p.own) },
      { label: 'Saved', list: g.playlists.filter((p) => !p.own) },
    ].filter((p) => p.list.length > 0);
  }
</script>

<div class="choices" bind:this={root}>
  {#if loading}
    <p class="status"><i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i> Getting your playlists…</p>
  {:else if failed}
    <LoadError what="your playlists" onRetry={() => void load()} />
  {:else}
    <p class="hint">Turn on the playlists you want in your library. They download right away, then stay up to date on their own.</p>
    <div class="search-field">
      <i class="pxi pxi-search" aria-hidden="true"></i>
      <input type="search" class="search" aria-label="Search playlists" placeholder="Search playlists" bind:value={search} />
    </div>

    {#each shown as g (g.platform)}
      {@const platform = platformLabel(g.platform)}
      <section aria-labelledby="group-{g.platform}">
        <h2 id="group-{g.platform}">{platform}</h2>
        {#if g.account === 'failed'}
          <p class="note problem">{platform} didn't answer, so only playlists already in your library are shown.</p>
        {:else if g.account === 'not_connected' && isYoutubeMusic(g)}
          <p class="note">Connect it to see your playlists and Liked Music here.</p>
          <div class="connect"><YoutubeMusicConnect onConnected={() => void load(true)} /></div>
        {:else if g.account === 'not_connected'}
          <p class="note">Connect {platform} under Providers in Tools to see your playlists here.</p>
        {:else if g.account === 'links_only'}
          <p class="note">{platform} accounts can't be connected yet. Paste a playlist link in Download to add one.</p>
        {/if}
        {#each parts(g) as part (part.label)}
          {#if part.label}<h3>{part.label}</h3>{/if}
          <ul>
            {#each part.list as p (p.url || p.library?.id)}
              <PlaylistRow
                playlist={p}
                {platform}
                onChange={() => load()}
                onOpen={(e) => { const own = p.library; if (own) openFromCard(e, () => lib.drillIntoPlaylist(own)); }}
              />
            {/each}
          </ul>
        {/each}
      </section>
    {:else}
      <div class="empty"><p class="empty-title">No playlists match "{search.trim()}"</p></div>
    {/each}
  {/if}
</div>

<style>
  .choices { display: flex; flex-direction: column; gap: 16px; }
  .hint, .note { margin: 0; max-width: 64ch; font-size: 14px; line-height: 1.45; color: var(--muted); }
  .note { margin-bottom: 8px; font-size: 13px; }
  .problem { color: var(--error); }
  .connect { margin: 0 0 16px; }
  .search-field { position: relative; width: 100%; max-width: 360px; }
  .search-field .pxi { position: absolute; top: 50%; left: 12px; margin-top: -8px; font-size: 16px; line-height: 1; color: var(--muted-2); pointer-events: none; }
  .search-field .search { width: 100%; max-width: none; padding-left: 36px; }
  section { margin-top: 12px; }
  h2 { margin: 0 0 4px; font-size: 18px; font-weight: 600; color: var(--text-bright); }
  h3 { margin: 16px 0 6px; font-size: 13px; font-weight: 500; color: var(--muted); }
  ul { margin: 0; padding: 0; list-style: none; }
  .status { display: flex; align-items: center; justify-content: center; gap: 8px; }
  .status .pxi { font-size: 16px; }
  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .search-field { max-width: none; }
    .search-field .search { min-height: 44px; }
  }
</style>
