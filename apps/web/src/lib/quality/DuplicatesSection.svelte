<script lang="ts">
  import { onMount } from 'svelte';
  import { flip } from 'svelte/animate';
  import {
    getAlbumNames,
    getArtistNames,
    getDuplicateGroups,
    getIgnoredDuplicates,
    ignoreDuplicatePair,
    mergeAlbums,
    mergeArtists,
    mergeTracks,
    restoreIgnoredDuplicate,
  } from '../api';
  import { collapse, duration, roll } from '../motion';
  import type { DedupIgnoreDto, DuplicateEntityType, DuplicateGroupDto } from '../types';
  import DuplicateGroup from './DuplicateGroup.svelte';
  import Skeleton from './Skeleton.svelte';

  const entityTabs: { value: DuplicateEntityType; label: string }[] = [
    { value: 'artists', label: 'Artists' },
    { value: 'albums', label: 'Albums' },
    { value: 'tracks', label: 'Tracks' },
  ];

  let entityType: DuplicateEntityType = $state('artists');
  let groups: DuplicateGroupDto[] = $state([]);
  let ignored: DedupIgnoreDto[] = $state([]);
  let loading = $state(false);
  let error: string | null = $state(null);
  let operationError: string | null = $state(null);
  let activeGroup = $state<string | null>(null);
  let targetByGroup: Record<string, number> = $state({});
  /** Set once the person has dealt with a group, so the empty state reads "left", not "found". */
  let resolvedAny = $state(false);
  let names: Record<string, string> = $state({});
  let shownIgnored = $state(20);
  let duplicateRequestId = 0;

  function groupKey(group: DuplicateGroupDto): string {
    return `${group.entity_type}:${group.candidates.map(candidate => candidate.id).sort((a, b) => a - b).join(',')}`;
  }

  function chosenTarget(group: DuplicateGroupDto): number {
    return targetByGroup[groupKey(group)] ?? group.suggested_target_id;
  }

  function chooseTarget(group: DuplicateGroupDto, targetId: number) {
    targetByGroup = { ...targetByGroup, [groupKey(group)]: targetId };
  }

  function rememberNames(list: DuplicateGroupDto[]) {
    const next = { ...names };
    for (const group of list) {
      for (const candidate of group.candidates) next[`${group.entity_type}:${candidate.id}`] = candidate.name;
    }
    names = next;
  }

  function addIgnoredPairs(type: DuplicateGroupDto['entity_type'], pairs: [number, number][]) {
    const existing = new Set(ignored.map(pair => `${pair.entity_type}:${pair.id_a}:${pair.id_b}`));
    const additions: DedupIgnoreDto[] = [];
    for (const [left, right] of pairs) {
      const idA = Math.min(left, right);
      const idB = Math.max(left, right);
      const key = `${type}:${idA}:${idB}`;
      if (!existing.has(key)) {
        existing.add(key);
        additions.push({ entity_type: type, id_a: idA, id_b: idB });
      }
    }
    ignored = [...ignored, ...additions];
  }

  async function loadDuplicates() {
    const requestId = ++duplicateRequestId;
    const requestedType = entityType;
    loading = true;
    error = null;
    try {
      const [nextGroups, nextIgnored] = await Promise.all([
        getDuplicateGroups(requestedType),
        getIgnoredDuplicates(requestedType),
      ]);
      if (requestId !== duplicateRequestId || requestedType !== entityType) return;
      groups = nextGroups;
      ignored = nextIgnored;
      targetByGroup = {};
      resolvedAny = false;
      rememberNames(nextGroups);
      if (nextIgnored.length > 0) void loadIgnoredNames();
    } catch {
      if (requestId !== duplicateRequestId || requestedType !== entityType) return;
      error = `Couldn’t scan for duplicate ${requestedType}.`;
    } finally {
      if (requestId === duplicateRequestId) loading = false;
    }
  }

  async function selectEntityType(next: DuplicateEntityType) {
    entityType = next;
    await loadDuplicates();
  }

  async function mergeGroup(group: DuplicateGroupDto) {
    const targetId = chosenTarget(group);
    const sourceIds = group.candidates.map(candidate => candidate.id).filter(id => id !== targetId);
    if (!group.candidates.some(candidate => candidate.id === targetId) || sourceIds.length === 0) return;

    const key = groupKey(group);
    activeGroup = key;
    operationError = null;
    try {
      if (group.entity_type === 'artist') await mergeArtists(sourceIds, targetId);
      else if (group.entity_type === 'album') await mergeAlbums(sourceIds, targetId);
      else await mergeTracks(sourceIds, targetId);
      // Keep the current queue stable after a merge. The user can explicitly
      // request a fresh analysis with Refresh when ready.
      groups = groups.filter(candidateGroup => groupKey(candidateGroup) !== key);
      ignored = ignored.filter(pair => !sourceIds.includes(pair.id_a) && !sourceIds.includes(pair.id_b));
      targetByGroup = {};
      resolvedAny = true;
    } catch {
      operationError = 'Couldn’t merge them.';
    } finally {
      activeGroup = null;
    }
  }

  async function ignoreGroup(group: DuplicateGroupDto) {
    const requestedType = entityType;
    const pairs: [number, number][] = [];
    for (let i = 0; i < group.candidates.length; i++) {
      for (let j = i + 1; j < group.candidates.length; j++) {
        pairs.push([group.candidates[i].id, group.candidates[j].id]);
      }
    }

    const key = groupKey(group);
    activeGroup = key;
    operationError = null;
    try {
      for (const [idA, idB] of pairs) {
        await ignoreDuplicatePair(requestedType, idA, idB);
      }
      addIgnoredPairs(group.entity_type, pairs);
      groups = groups.filter(candidateGroup => groupKey(candidateGroup) !== key);
      resolvedAny = true;
    } catch {
      operationError = 'Couldn’t save that.';
    } finally {
      activeGroup = null;
    }
  }

  async function excludeCandidate(group: DuplicateGroupDto, excludedId: number) {
    const requestedType = entityType;
    const excluded = group.candidates.find(candidate => candidate.id === excludedId);
    const otherCandidates = group.candidates.filter(candidate => candidate.id !== excludedId);
    if (!excluded || otherCandidates.length < 2) return;

    const key = groupKey(group);
    activeGroup = key;
    operationError = null;
    try {
      const pairs = otherCandidates.map(candidate => [excludedId, candidate.id] as [number, number]);
      for (const [idA, idB] of pairs) {
        await ignoreDuplicatePair(requestedType, idA, idB);
      }
      addIgnoredPairs(group.entity_type, pairs);
      const remaining = group.candidates.filter(candidate => candidate.id !== excludedId);
      const updatedGroups: DuplicateGroupDto[] = [];
      for (const candidateGroup of groups) {
        if (groupKey(candidateGroup) !== key) {
          updatedGroups.push(candidateGroup);
        } else if (remaining.length > 1) {
          const suggestedTargetId = remaining.some(candidate => candidate.id === group.suggested_target_id)
            ? group.suggested_target_id
            : remaining[0].id;
          updatedGroups.push({ ...group, candidates: remaining, suggested_target_id: suggestedTargetId });
        }
      }
      groups = updatedGroups;
      targetByGroup = {};
    } catch {
      operationError = 'Couldn’t save that.';
    } finally {
      activeGroup = null;
    }
  }

  async function undoIgnore(pair: DedupIgnoreDto) {
    const requestedType = entityType;
    operationError = null;
    try {
      await restoreIgnoredDuplicate(requestedType, pair.id_a, pair.id_b);
      ignored = ignored.filter(existing =>
        !(existing.entity_type === pair.entity_type
          && existing.id_a === pair.id_a
          && existing.id_b === pair.id_b)
      );
    } catch {
      operationError = 'Couldn’t undo that.';
    }
  }

  // Marked pairs only carry ids; fetch the names for artists and albums in one request each.
  async function loadIgnoredNames() {
    const type = entityType;
    try {
      const next = { ...names };
      if (type === 'artists') for (const artist of await getArtistNames()) next[`artist:${artist.id}`] ??= artist.name;
      else if (type === 'albums') for (const album of await getAlbumNames()) next[`album:${album.id}`] ??= album.title;
      names = next;
    } catch {
      // Without names the rows fall back to "Artist #12"; nothing else depends on them.
    }
  }

  function pairName(type: string, id: number): string {
    return names[`${type}:${id}`] ?? `${type[0].toUpperCase()}${type.slice(1)} #${id}`;
  }

  onMount(() => {
    void loadDuplicates();
  });
</script>

<div class="toolbar">
  <div class="filter-group" role="group" aria-label="What to look for duplicates in">
    {#each entityTabs as tab (tab.value)}
      <button
        class="filter-btn"
        class:active={entityType === tab.value}
        aria-pressed={entityType === tab.value}
        onclick={() => selectEntityType(tab.value)}
      >
        {tab.label}
      </button>
    {/each}
  </div>
  <div class="toolbar-end">
    {#if !loading && !error && groups.length > 0}
      <span class="review"><span class="num" use:roll={groups.length}>{groups.length}</span> to review</span>
    {/if}
    <button class="btn-secondary btn-sm" onclick={loadDuplicates} disabled={loading}>
      {#if loading}
        <i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Refreshing…
      {:else}
        Refresh
      {/if}
    </button>
  </div>
</div>

{#if operationError}
  <div class="callout callout-error" role="alert">
    <i class="pxi pxi-square-alert" aria-hidden="true"></i>
    <div class="callout-body">
      <strong>{operationError}</strong>
      <span>Try again.</span>
    </div>
  </div>
{/if}

{#if error}
  <div class="callout callout-error" role="alert">
    <i class="pxi pxi-square-alert" aria-hidden="true"></i>
    <div class="callout-body">
      <strong>{error}</strong>
      <span><button class="btn-secondary btn-sm" onclick={loadDuplicates}>Try again</button></span>
    </div>
  </div>
{:else if loading}
  <p class="scanning" role="status">Looking for duplicate {entityType}. A large library takes a few seconds.</p>
  <Skeleton rows={3} lines={2} />
{:else}
  <ul class="groups">
    {#each groups as group (groupKey(group))}
      {@const key = groupKey(group)}
      <li animate:flip={{ duration: duration(220) }} out:collapse={{ ms: 220 }}>
        <DuplicateGroup
          {group}
          groupId={key}
          targetId={chosenTarget(group)}
          busy={activeGroup === key}
          onchoose={(id) => chooseTarget(group, id)}
          onmerge={() => mergeGroup(group)}
          onignore={() => ignoreGroup(group)}
          onexclude={(id) => excludeCandidate(group, id)}
        />
      </li>
    {/each}
  </ul>
  {#if groups.length === 0}
    <div class="empty" class:settle={resolvedAny}>
      <i class="pxi pxi-check" aria-hidden="true"></i>
      <p class="empty-title">{resolvedAny ? `No duplicate ${entityType} left` : `No duplicate ${entityType} found`}</p>
      {#if resolvedAny}<p class="empty-hint">Refresh to look for new matches.</p>{/if}
    </div>
  {/if}
{/if}

{#if ignored.length > 0 && !loading}
  <section class="ignored">
    <h2>Marked as different</h2>
    <ul class="pairs">
      {#each ignored.slice(0, shownIgnored) as pair (pair.entity_type + ':' + pair.id_a + ':' + pair.id_b)}
        <li animate:flip={{ duration: duration(220) }} out:collapse={{ ms: 200 }}>
          <span class="pair-names">{pairName(pair.entity_type, pair.id_a)} and {pairName(pair.entity_type, pair.id_b)}</span>
          <button
            class="btn-ghost btn-sm quiet"
            onclick={() => undoIgnore(pair)}
            aria-label="Undo: {pairName(pair.entity_type, pair.id_a)} and {pairName(pair.entity_type, pair.id_b)} are different"
          >Undo</button>
        </li>
      {/each}
    </ul>
    {#if ignored.length > shownIgnored}<button class="btn-secondary btn-sm" onclick={() => (shownIgnored += 50)}>Show more</button>{/if}
  </section>
{/if}

<style>
  .toolbar-end {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-left: auto;
  }
  .review {
    font-size: 13px;
    color: var(--muted-2);
    font-variant-numeric: tabular-nums;
  }
  .num { display: inline-block; }
  .scanning {
    margin: 0 0 4px;
    font-size: 13px;
    line-height: 1.45;
    color: var(--muted);
  }

  .groups {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .groups > li {
    padding: 20px 0 24px;
    border-top: 1px solid var(--border);
  }
  .groups > li:first-child { border-top: 0; padding-top: 12px; }

  .empty.settle { animation: settle var(--motion-normal) var(--ease-out) 200ms backwards; }
  @keyframes settle { from { opacity: 0; } }
  @media (prefers-reduced-motion: reduce) {
    .empty.settle { animation: none; }
  }

  .ignored { margin-top: 32px; }
  .ignored h2 { margin: 0 0 4px; font-size: 16px; font-weight: 600; color: var(--text-bright); }
  .quiet {
    border-color: transparent;
    color: var(--muted);
  }
  .pairs {
    list-style: none;
    margin: 4px 0 12px;
    padding: 0;
  }
  .pairs li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 44px;
    font-size: 14px;
  }
  .pairs li + li { border-top: 1px solid var(--border-soft); }
  .pair-names {
    min-width: 0;
    overflow-wrap: anywhere;
    color: var(--text);
  }
</style>
