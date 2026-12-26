<script lang="ts">
  import { untrack } from 'svelte';
  import {
    batchFetchAlbumCovers,
    batchFetchArtistIcons,
    cleanupOrphans,
    getAiCleanupLog,
    getOrphans,
    getPlaylistConsistencyIssues,
    renumberPlaylist,
  } from '../api';
  import type { AiCleanupLogDto, OrphanedEntityDto, PlaylistConsistencyIssueDto } from '../types';
  import ConfirmBar from './ConfirmBar.svelte';
  import Disclosure from './Disclosure.svelte';
  import { joinList, plural, when } from './format';
  import Skeleton from './Skeleton.svelte';

  let { active }: { active: boolean } = $props();

  type Block = 'orphans' | 'playlists' | 'images';

  let orphans: OrphanedEntityDto[] = $state([]);
  let playlistIssues: PlaylistConsistencyIssueDto[] = $state([]);
  let log: AiCleanupLogDto[] = $state([]);
  let loading = $state(false);
  let error: string | null = $state(null);
  /** The outcome of the last action, shown next to the thing that was acted on. */
  let message: { block: Block; text: string } | null = $state(null);
  let working: string | null = $state(null);
  let iconsFetching = $state(false);
  let coversFetching = $state(false);
  let confirmingDelete = $state(false);

  async function load() {
    loading = true;
    error = null;
    try {
      [orphans, playlistIssues, log] = await Promise.all([getOrphans(), getPlaylistConsistencyIssues(), getAiCleanupLog()]);
    } catch {
      error = 'Couldn’t load the cleanup list.';
    } finally {
      loading = false;
    }
  }

  // Reload each time the person comes back to this view.
  $effect(() => {
    if (active) untrack(() => void load());
  });

  let orphanArtists = $derived(orphans.filter(orphan => orphan.entity_type === 'artist').length);
  let orphanAlbums = $derived(orphans.length - orphanArtists);
  let orphanSummary = $derived(
    joinList([
      ...(orphanArtists > 0 ? [plural(orphanArtists, 'artist')] : []),
      ...(orphanAlbums > 0 ? [plural(orphanAlbums, 'album')] : []),
    ]),
  );

  async function removeOrphans() {
    if (orphans.length === 0) return;
    working = 'orphans';
    error = null;
    message = null;
    try {
      const result = await cleanupOrphans();
      const deleted = joinList([
        ...(result.artists_deleted > 0 ? [plural(result.artists_deleted, 'artist')] : []),
        ...(result.albums_deleted > 0 ? [plural(result.albums_deleted, 'album')] : []),
      ]);
      message = { block: 'orphans', text: deleted ? `Deleted ${deleted}.` : 'Nothing was deleted.' };
      await load();
    } catch {
      error = 'Couldn’t delete them.';
    } finally {
      working = null;
      confirmingDelete = false;
    }
  }

  async function fixPlaylist(issue: PlaylistConsistencyIssueDto) {
    working = `playlist:${issue.playlist_id}`;
    error = null;
    message = null;
    try {
      await renumberPlaylist(issue.playlist_id);
      message = { block: 'playlists', text: `Renumbered “${issue.playlist_name}”.` };
      await load();
    } catch {
      error = 'Couldn’t renumber the playlist.';
    } finally {
      working = null;
    }
  }

  async function fetchImages(kind: 'icons' | 'covers') {
    if (kind === 'icons') iconsFetching = true;
    else coversFetching = true;
    error = null;
    message = null;
    try {
      const result = kind === 'icons' ? await batchFetchArtistIcons() : await batchFetchAlbumCovers();
      message = { block: 'images', text: `${result.count} fetched, ${result.skipped} not found.` };
    } catch {
      error = 'Couldn’t fetch the images.';
    } finally {
      if (kind === 'icons') iconsFetching = false;
      else coversFetching = false;
    }
  }

  function issueText(issue: PlaylistConsistencyIssueDto): string {
    const parts = [plural(issue.track_count, 'track')];
    if (issue.duplicate_positions.length > 0) {
      parts.push(`position${issue.duplicate_positions.length === 1 ? '' : 's'} ${issue.duplicate_positions.join(', ')} used more than once`);
    }
    if (issue.missing_positions > 0) parts.push(`${plural(issue.missing_positions, 'position')} missing`);
    return parts.join(', ');
  }

  const RECENT = 8;
  let recent = $derived(log.slice(0, RECENT));
  let older = $derived(log.slice(RECENT));

</script>

<div class="toolbar">
  <button class="btn-secondary btn-sm toolbar-end" onclick={load} disabled={loading}>
    {#if loading}
      <i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Refreshing…
    {:else}
      Refresh
    {/if}
  </button>
</div>

{#if error}
  <div class="callout callout-error" role="alert">
    <i class="pxi pxi-square-alert" aria-hidden="true"></i>
    <div class="callout-body">
      <strong>{error}</strong>
      <span>Try again.</span>
    </div>
  </div>
{/if}

{#snippet entry(item: AiCleanupLogDto)}
  {@const before = item.before_artists.join(', ')}
  {@const after = item.after_artists.join(', ')}
  <li>
    <p class="change">
      <span class="was">{item.before_title}</span>
      <i class="pxi pxi-arrow-right" aria-hidden="true"></i>
      <span class="now">{item.after_title}</span>
    </p>
    {#if before !== after}
      <p class="change small">
        <span class="was">{before || 'No artist'}</span>
        <i class="pxi pxi-arrow-right" aria-hidden="true"></i>
        <span class="now">{after || 'No artist'}</span>
      </p>
    {/if}
    {#if when(item.created_at)}<p class="when">{when(item.created_at)}</p>{/if}
  </li>
{/snippet}

{#if loading && orphans.length + playlistIssues.length + log.length === 0}
  <Skeleton rows={4} />
{:else}
  <div class="blocks">
    <section>
      <h2>Artists and albums with no tracks</h2>
      {#if orphans.length === 0}
        <p class="quiet">Nothing to remove.</p>
      {:else}
        <div class="line">
          {#if confirmingDelete}
            <ConfirmBar
              message="Delete {orphanSummary} that have no tracks? This can't be undone."
              confirmLabel="Delete"
              busyLabel="Deleting…"
              danger
              busy={working === 'orphans'}
              oncancel={() => { confirmingDelete = false; }}
              onconfirm={removeOrphans}
            />
          {:else}
            <p class="text">{orphanSummary} no longer have any tracks.</p>
            <button class="btn-danger btn-sm" onclick={() => { confirmingDelete = true; }} disabled={working != null}>Delete all</button>
          {/if}
        </div>
        <Disclosure label="What would be deleted">
          <ul class="orphans">
            {#each orphans as orphan (orphan.entity_type + orphan.id)}
              <li>{orphan.name} <span class="kind">{orphan.entity_type}</span></li>
            {/each}
          </ul>
        </Disclosure>
      {/if}
      {#if message?.block === 'orphans'}<p class="result" role="status">{message.text}</p>{/if}
    </section>

    <section>
      <h2>Playlist order</h2>
      {#if playlistIssues.length === 0}
        <p class="quiet">All playlists are in order.</p>
      {:else}
        <ul class="rows">
          {#each playlistIssues as issue (issue.playlist_id)}
            <li class="line">
              <div class="issue">
                <span class="issue-name">{issue.playlist_name}</span>
                <span class="issue-text">{issueText(issue)}</span>
              </div>
              <button class="btn-secondary btn-sm" onclick={() => fixPlaylist(issue)} disabled={working != null}>
                {#if working === `playlist:${issue.playlist_id}`}
                  <i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Renumbering…
                {:else}
                  Renumber
                {/if}
              </button>
            </li>
          {/each}
        </ul>
      {/if}
      {#if message?.block === 'playlists'}<p class="result" role="status">{message.text}</p>{/if}
    </section>

    <section>
      <h2>Missing images</h2>
      <p class="text">Looks up artist icons and album covers from the links you already have.</p>
      <div class="buttons">
        <button class="btn-secondary btn-sm" onclick={() => fetchImages('icons')} disabled={iconsFetching}>
          {#if iconsFetching}
            <i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Fetching icons…
          {:else}
            Fetch artist icons
          {/if}
        </button>
        <button class="btn-secondary btn-sm" onclick={() => fetchImages('covers')} disabled={coversFetching}>
          {#if coversFetching}
            <i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Fetching covers…
          {:else}
            Fetch album covers
          {/if}
        </button>
      </div>
      {#if message?.block === 'images'}<p class="result" role="status">{message.text}</p>{/if}
    </section>

    <section>
      <h2>What AI changed</h2>
      {#if log.length === 0}
        <p class="quiet">No changes yet.</p>
      {:else}
        <ul class="rows log">
          {#each recent as item (item.id)}{@render entry(item)}{/each}
        </ul>
        {#if older.length > 0}
          <Disclosure label="Older changes" count={older.length}>
            <ul class="rows log">
              {#each older as item (item.id)}{@render entry(item)}{/each}
            </ul>
          </Disclosure>
        {/if}
      {/if}
    </section>
  </div>
{/if}

<style>
  .toolbar-end { margin-left: auto; }
  .blocks {
    display: flex;
    flex-direction: column;
  }
  section {
    padding: 24px 0;
    border-top: 1px solid var(--border);
  }
  section:first-child { padding-top: 8px; border-top: 0; }
  h2 {
    margin: 0 0 8px;
    font-size: 16px;
    font-weight: 600;
    color: var(--text-bright);
  }
  .text,
  .quiet {
    margin: 0;
    font-size: 14px;
    line-height: 1.45;
    color: var(--muted);
  }
  .quiet { color: var(--muted-2); }
  .line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px 16px;
    margin-bottom: 4px;
  }
  .line .text { flex: 1 1 240px; }
  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 12px;
  }
  .result {
    margin: 12px 0 0;
    font-size: 13px;
    color: var(--muted);
  }

  .rows {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .rows > li { border-top: 1px solid var(--border-soft); }
  .rows > li:first-child { border-top-color: var(--border); }
  .rows > .line {
    margin: 0;
    padding: 10px 0;
    min-height: 56px;
    flex-wrap: nowrap;
  }
  .issue {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .issue-name {
    font-size: 14px;
    color: var(--text-bright);
    overflow-wrap: anywhere;
  }
  .issue-text {
    font-size: 13px;
    color: var(--muted-2);
  }

  .orphans {
    list-style: none;
    margin: 4px 0 8px;
    padding: 0;
    columns: 3 220px;
    column-gap: 24px;
    font-size: 14px;
    color: var(--text);
  }
  .orphans li {
    break-inside: avoid;
    padding: 4px 0;
    overflow-wrap: anywhere;
  }
  .kind { color: var(--muted-2); font-size: 13px; }

  .log > li { padding: 12px 0; }
  .change {
    display: flex;
    align-items: baseline;
    flex-wrap: wrap;
    gap: 2px 8px;
    margin: 0;
    font-size: 14px;
    line-height: 1.4;
    overflow-wrap: anywhere;
  }
  .change.small { font-size: 13px; margin-top: 2px; }
  .change .pxi { font-size: 14px; color: var(--muted-2); align-self: center; }
  .was { color: var(--muted-2); }
  .now { color: var(--text-bright); }
  .when {
    margin: 4px 0 0;
    font-size: 13px;
    color: var(--muted-2);
  }
</style>
