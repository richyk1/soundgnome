<script lang="ts">
  import { getSyncSchedules, createSyncSchedule, deleteSyncSchedule } from '../api';
  import type { SyncScheduleDto } from '../api';
  import type { ReferenceDto } from '../types';
  import { platformLabel } from './platform';

  let { artistId, artistName, references }: {
    artistId: number;
    artistName: string;
    references: ReferenceDto[];
  } = $props();

  // Module-level cache so the artist detail page and the edit modal don't
  // each fetch/hold their own out-of-sync copy of the subscription list.
  let syncSchedules: SyncScheduleDto[] = $state([]);
  let syncSchedulesLoaded = $state(false);
  let syncTogglingRefId: number | null = $state(null);
  let syncError: string | null = $state(null);

  async function loadSyncSchedules() {
    try {
      syncSchedules = await getSyncSchedules();
    } catch (e: unknown) {
      syncError = e instanceof Error ? e.message : String(e);
    } finally {
      syncSchedulesLoaded = true;
    }
  }

  function findSubscription(referenceId: number): SyncScheduleDto | undefined {
    return syncSchedules.find(
      (s) => s.entity_type === 'artist' && s.artist_id === artistId && s.reference_id === referenceId,
    );
  }

  async function toggleSourceSync(referenceId: number) {
    syncError = null;
    syncTogglingRefId = referenceId;
    try {
      const existing = findSubscription(referenceId);
      if (existing) {
        await deleteSyncSchedule(existing.id);
        syncSchedules = syncSchedules.filter((s) => s.id !== existing.id);
      } else {
        const created = await createSyncSchedule({
          artist_id: artistId,
          reference_id: referenceId,
          label: artistName.trim() || undefined,
        });
        syncSchedules = [...syncSchedules, created];
      }
    } catch (e: unknown) {
      syncError = e instanceof Error ? e.message : String(e);
    } finally {
      syncTogglingRefId = null;
    }
  }

  $effect(() => {
    if (!syncSchedulesLoaded) loadSyncSchedules();
  });

  // Spotify/SoundCloud artists carry a `Metadata` reference (their durable
  // artist ID), while YouTube Music artists carry a `Source` reference —
  // both are usable as a sync target. A `Metadata` reference is only
  // eligible when its platform is actually a valid artist sync source
  // (mirrors `domain::schedule::is_eligible_artist_sync_reference`) — e.g.
  // a MusicBrainz `Metadata` reference is enrichment-only and can never be
  // synced from directly.
  const ARTIST_SOURCE_PLATFORMS = new Set(['Spotify', 'SoundCloud', 'YoutubeMusic']);
  let sources = $derived(
    references.filter((r) => {
      if (!r.external_url) return false;
      if (r.ref_type === 'Source') return true;
      if (r.ref_type === 'Metadata') return ARTIST_SOURCE_PLATFORMS.has(r.platform);
      return false;
    }),
  );
</script>

<div class="sync-panel">
  <span class="sync-title">Automatic sync</span>
  {#if !syncSchedulesLoaded}
    <span class="sync-note">Loading…</span>
  {:else if sources.length === 0}
    <span class="sync-note">Add a Spotify, SoundCloud or YouTube Music link to sync this artist automatically.</span>
  {:else}
    {#each sources as ref (ref.id)}
      {@const subscribed = ref.id != null && !!findSubscription(ref.id)}
      <label class="sync-source" class:active={subscribed}>
        <input
          type="checkbox"
          checked={subscribed}
          disabled={ref.id == null || syncTogglingRefId === ref.id}
          onchange={() => ref.id != null && toggleSourceSync(ref.id)}
        />
        <span>{platformLabel(ref.platform)}</span>
      </label>
    {/each}
  {/if}
  {#if syncError}
    <span class="sync-error" role="alert">{syncError}</span>
  {/if}
</div>

<style>
  .sync-panel { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 16px; margin-top: 4px; font-size: 13px; }
  .sync-title { color: var(--muted); font-weight: 500; }
  .sync-source { display: inline-flex; align-items: center; gap: 6px; min-height: 32px; color: var(--muted); cursor: pointer; }
  .sync-source.active { color: var(--text-bright); }
  .sync-source input[type="checkbox"] { flex: none; width: 16px; height: 16px; min-width: 0; min-height: 0; margin: 0; cursor: pointer; }
  .sync-note { color: var(--muted); }
  .sync-error { color: var(--error); }
  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .sync-source { min-height: 44px; }
  }
</style>
