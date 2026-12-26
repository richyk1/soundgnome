<script lang="ts">
  import { setContext, getContext } from 'svelte';
  import { lib, LIBRARY_PLAYER, createLibraryPlayer, type LibraryPlayer, type Tab } from '../lib/library/store.svelte';
  import ArtistTab from '../lib/library/ArtistTab.svelte';
  import AlbumTab from '../lib/library/AlbumTab.svelte';
  import TracksTab from '../lib/library/TracksTab.svelte';
  import PlaylistsTab from '../lib/library/PlaylistsTab.svelte';
  import EditModal from '../lib/library/EditModal.svelte';
  import { GLOBAL_PLAYER, type GlobalPlayer } from '../lib/player';
  import { runNavigation } from '../lib/navigation-motion';
  import { slideIndicator, roll } from '../lib/motion';
  let { onNavigateLiked, onNavigateReview }: { onNavigateLiked?: () => void; onNavigateReview?: () => void } = $props();

  const LIB_TABS: { id: Tab; label: string }[] = [
    { id: 'tracks', label: 'Tracks' },
    { id: 'playlists', label: 'Playlists' },
    { id: 'albums', label: 'Albums' },
    { id: 'artists', label: 'Artists' },
  ];

  let libraryHeaderHeight = $state(0);

  // ── Playback: driven by the single app-wide player mounted in the shell,
  // so it keeps playing as the user navigates away from the library. ─────────
  const player = getContext<GlobalPlayer>(GLOBAL_PLAYER);

  setContext<LibraryPlayer>(LIBRARY_PLAYER, createLibraryPlayer(player, () => lib.filteredTracks));

  // Ensure the active tab and lightweight counts are loaded (SWR: never wipes cached data).
  $effect(() => {
    lib.ensureTabLoaded();
  });

  // Browser back / forward
  $effect(() => {
    function onPopState() { runNavigation(() => lib.applyHash()); }
    window.addEventListener('popstate', onPopState);
    return () => window.removeEventListener('popstate', onPopState);
  });

  // Keyboard shortcuts
  $effect(() => {
    function onKeydown(e: KeyboardEvent) {
      const tgt = e.target as HTMLElement;
      const inInput = tgt.tagName === 'INPUT' || tgt.tagName === 'TEXTAREA' || tgt.tagName === 'SELECT';
      if (lib.editState || inInput || tgt.closest('dialog')) return;
      if (e.key === 's') {
        e.preventDefault();
        document.querySelector<HTMLInputElement>('.library-page .search')?.focus();
      } else if (e.key === 'e' && lib.hoveredItem) {
        e.preventDefault();
        lib.openEditForHovered();
      } else if (e.key === 'Backspace' && !e.metaKey && !e.ctrlKey) {
        if (lib.drillAlbumId != null) { e.preventDefault(); runNavigation(() => lib.navigate(lib.tab, lib.drillArtistId ?? undefined)); }
        else if (lib.drillArtistId != null) { e.preventDefault(); runNavigation(() => lib.navigate(lib.tab)); }
      } else if (e.key === 'Escape') {
        if (lib.mergePicking) { e.preventDefault(); lib.cancelMergePicking(); }
        else if (lib.selectedArtistIds.size > 0) { e.preventDefault(); lib.clearArtistSelection(); }
        else if (lib.albumMergePicking) { e.preventDefault(); lib.cancelAlbumMergePicking(); }
        else if (lib.selectedAlbumIds.size > 0) { e.preventDefault(); lib.clearAlbumSelection(); }
      } else if (e.key === 'm' && lib.tab === 'artists' && lib.selectedArtistIds.size >= 2) {
        e.preventDefault();
        if (lib.mergePicking) lib.cancelMergePicking();
        else lib.startMergePicking();
      } else if (e.key === 'm' && lib.tab === 'albums' && lib.selectedAlbumIds.size >= 2) {
        e.preventDefault();
        if (lib.albumMergePicking) lib.cancelAlbumMergePicking();
        else lib.startAlbumMergePicking();
      }
    }
    document.addEventListener('keydown', onKeydown);
    return () => document.removeEventListener('keydown', onKeydown);
  });

  const drilled = $derived(
    lib.drillArtistId != null || lib.drillAlbumId != null || lib.drillPlaylistId != null || !!lib.drillArtist || !!lib.drillAlbum,
  );

  // On a detail page the item's own title is the page heading, so the header only offers the way back.
  const back = $derived.by((): { label: string; go: () => void | Promise<void> } | null => {
    if (lib.drillPlaylistId != null) return { label: 'Playlists', go: () => lib.navigate('playlists') };
    if (lib.drillArtist && lib.drillAlbum) return { label: lib.drillArtist.name, go: lib.backToArtist };
    if (drilled) return { label: lib.tab === 'artists' ? 'Artists' : 'Albums', go: lib.backToRoot };
    return null;
  });

  // Phones have no sidebar, so the header carries the one count: of what is listed now.
  const shownCount = $derived(
    lib.tab === 'tracks' ? lib.tracksTotal : lib.tab === 'artists' ? lib.artistsTotal : lib.tab === 'albums' ? lib.albumsTotal : lib.playlistsTotal,
  );
</script>

<div class="library-page" style:--library-header-height={`${libraryHeaderHeight}px`}>
  <!-- Title row and section tabs stay pinned while the collection scrolls. -->
  <div class="lib-top" bind:clientHeight={libraryHeaderHeight}>
  <header class="page-header">
    <div class="header-titles">
      {#if back}
        <button class="back-link" onclick={() => runNavigation(back.go)}>
          <i class="pxi pxi-chevron-left" aria-hidden="true"></i>{back.label}
        </button>
      {:else}
        <h1>{lib.tab === 'artists' ? 'Artists' : lib.tab === 'albums' ? 'Albums' : lib.tab === 'tracks' ? 'Tracks' : 'Playlists'}</h1>
{#if lib.tab !== 'playlists'}<p class="mobile-count"><span use:roll={shownCount}>{shownCount}</span> {lib.tab}{lib.tab === 'tracks' && lib.trackFilter === 'review' ? ' to review' : ''}</p>{/if}
      {/if}
    </div>
    <div class="header-right">
      <button class="btn-header mobile-liked" aria-label="Open liked tracks" onclick={() => onNavigateLiked?.()}>
        <i class="pxi pxi-heart" aria-hidden="true"></i>
      </button>
      <button class="btn-header" aria-label={lib.refreshing ? 'Refreshing library' : 'Refresh library'} onclick={lib.handleRefresh} disabled={lib.refreshing}>
        <i class="pxi pxi-refresh" class:pxi-spin={lib.refreshing} aria-hidden="true"></i>
        <span class="refresh-label">{lib.refreshing ? 'Refreshing…' : 'Refresh'}</span>
      </button>
    </div>
  </header>

  <nav class="tabs lib-tabs" aria-label="Library sections" use:slideIndicator>
    {#each LIB_TABS as t}
      <button class="tab" class:active={lib.tab === t.id} aria-current={lib.tab === t.id ? 'page' : undefined} onclick={() => runNavigation(() => lib.switchTab(t.id))}>{t.label}</button>
    {/each}
  </nav>
  </div>


  {#if (lib.tab === 'artists' || lib.tab === 'albums') && (lib.batchFetchingArtists || lib.batchFetchingAlbums || lib.batchFetchResult)}
    <div class="batch-tools">
      {#if lib.tab === 'artists'}
        <button class="btn-header" onclick={() => lib.batchFetchArtistIconsAction()} disabled={lib.batchFetchingArtists}>
          <i class="pxi {lib.batchFetchingArtists ? 'pxi-loader pxi-spin' : 'pxi-image'}" aria-hidden="true"></i>
          {lib.batchFetchingArtists ? 'Fetching artist photos…' : 'Fetch missing artist photos'}
        </button>
      {:else if lib.tab === 'albums'}
        <button class="btn-header" onclick={() => lib.batchFetchAlbumCoversAction()} disabled={lib.batchFetchingAlbums}>
          <i class="pxi {lib.batchFetchingAlbums ? 'pxi-loader pxi-spin' : 'pxi-image'}" aria-hidden="true"></i>
          {lib.batchFetchingAlbums ? 'Fetching album covers…' : 'Fetch missing album covers'}
        </button>
      {/if}
      {#if lib.batchFetchResult}
        <span class="batch-result">{lib.batchFetchResult.count} fetched, {lib.batchFetchResult.skipped} not found</span>
      {/if}
    </div>
  {/if}

  {#if lib.tab === 'artists'}
    <ArtistTab />
  {:else if lib.tab === 'albums'}
    <AlbumTab />
  {:else if lib.tab === 'playlists'}
    <PlaylistsTab {onNavigateReview} />
  {:else}
    <TracksTab />
  {/if}
</div>

<EditModal />


<style>
  .library-page {
    width: 100%;
    box-sizing: border-box;
    padding: var(--space-page);
  }

  /* Pinned to the top of the scrolling content panel: it spans the page
     padding edge to edge on an opaque ground so rows pass cleanly beneath. */
  .lib-top {
    position: sticky;
    top: 0;
    z-index: 20;
    margin: calc(-1 * var(--space-page)) calc(-1 * var(--space-page)) 0;
    padding: var(--space-page) var(--space-page) 12px;
    background: var(--bg);
  }
  .page-header {
    display: flex;
    flex-direction: row;
    align-items: flex-end;
    justify-content: space-between;
    gap: 16px;
    margin: 0;
  }
  .header-titles { min-width: 0; }
  h1 {
    margin: 0;
    font-size: 32px;
    line-height: 1.05;
  }
  .header-right { display: flex; align-items: center; gap: 8px; flex-shrink: 0; }
  .mobile-liked, .mobile-count { display: none; }

  /* Phones only: the sidebar carries these sections on desktop. */
  .lib-tabs { display: none; }
  .batch-tools {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 12px;
    margin-bottom: 16px;
  }
  .batch-result {
    font-size: 13px;
    font-variant-numeric: tabular-nums;
    color: var(--muted);
  }

  .back-link {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-height: 40px;
    margin-left: -6px;
    padding: 0 8px 0 2px;
    border: 0;
    background: none;
    color: var(--muted);
    font: inherit;
    font-size: 15px;
    cursor: pointer;
  }
  .back-link:hover { color: var(--text-bright); }
  .back-link .pxi { font-size: 16px; }

  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .library-page { min-width: 0; }
    .lib-top { padding-top: 12px; padding-bottom: 0; }
    .page-header { align-items: center; gap: 8px; margin-bottom: 4px; }
    h1 { font-size: 28px; }
    .refresh-label { display: none; }
    .mobile-count {
      display: block;
      margin: 2px 0 0;
      font-size: 13px;
      font-variant-numeric: tabular-nums;
      color: var(--muted-2);
    }
    .mobile-count span { display: inline-block; }
    .mobile-liked { display: inline-flex; }
    .header-right { gap: 6px; }
    .header-right .btn-header { width: 44px; height: 44px; padding: 0; }
    /* 24px icons land on whole device pixels at 3×. */
    .header-right .btn-header .pxi { font-size: 24px; }
    .lib-tabs {
      display: grid;
      grid-template-columns: repeat(4, minmax(0, 1fr));
      gap: 0;
      margin: 0 calc(-1 * var(--space-page));
      padding: 0 var(--space-page);
      overflow: visible;
    }
    .lib-tabs .tab { justify-content: center; }
  }

  /* Detail pages (album, artist, playlist): the cover leads, no card chrome. */
  :global(.detail-hero) { display: flex; align-items: flex-end; gap: 20px; margin-bottom: 32px; }
  :global(.detail-cover) { width: 120px; height: 120px; flex: 0 0 auto; }
  :global(.detail-info) { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 4px; }
  :global(.detail-info h1) { margin: 0; font-size: 28px; line-height: 1.15; letter-spacing: -0.03em; overflow-wrap: anywhere; }
  :global(.detail-sub) { margin: 0; font-size: 14px; color: var(--muted); }
  :global(.detail-meta)::first-letter { text-transform: uppercase; }
  :global(.detail-meta) { margin: 0; font-size: 13px; font-variant-numeric: tabular-nums; color: var(--muted); }
  :global(.detail-actions) { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-top: 12px; }

  /* The clicked card's cover grows into the detail cover (see lib/library/morph.ts). */
  :global(:root[data-cover-morph] .detail-cover) { view-transition-name: cover-hero; }
  :global(::view-transition-group(cover-hero)) {
    animation-duration: var(--motion-normal);
    animation-timing-function: var(--ease-out);
    overflow: clip;
    border-radius: var(--radius-control);
  }
  :global(::view-transition-old(cover-hero)),
  :global(::view-transition-new(cover-hero)) { height: 100%; object-fit: cover; }

  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    :global(.detail-hero) { align-items: flex-start; gap: 16px; margin-bottom: 24px; }
    :global(.detail-info h1) { font-size: 24px; }
  }
</style>
