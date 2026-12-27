<script lang="ts">
  import { onMount } from 'svelte';
  import { fly, slide } from 'svelte/transition';
  import { getVersions, cleanTrackWithAI } from './api';
  import { matchLookup } from './matchLookup.svelte';
  import type { PendingValidationDto, PatchValidationBody, MatchCandidateDto } from './types';
  import ArtistMultiSelect from './library/ArtistMultiSelect.svelte';
  import PixelCover from './PixelCover.svelte';
  import { duration } from './motion';
  import { platformLabel } from './library/platform';
  import { failure } from './reasons';

  interface Props {
    track: PendingValidationDto;
    /** Sends the approval. Throws when it fails. */
    onApprove?: (id: number, patch: PatchValidationBody) => Promise<void>;
    /** Sends the rejection. Throws when it fails. */
    onReject?: (id: number) => Promise<void>;
    /** Called once the song is dealt with and the "done" state has been shown. */
    onResolved?: (id: number) => void;
    /** Opens straight into the edit form. */
    startEditing?: boolean;
  }

  let { track, onApprove, onReject, onResolved, startEditing = false }: Props = $props();

  let editing = $state(false);
  let actionError: string | null = $state(null);

  // Which button is working or just finished. Only one action runs per song.
  let busy: { key: string; phase: 'working' | 'done' } | null = $state(null);

  // Versions elsewhere of a blocked track. The search (yt-dlp, several subprocesses
  // per track) is expensive, so it runs on demand.
  let versionsRequested = $state(false);
  let versionsLoading = $state(false);
  let versions: MatchCandidateDto[] = $state([]);
  let versionsError: string | null = $state(null);
  let showOthers = $state(false);

  // editable copies, reset whenever the track changes
  let editTitle = $state('');
  let editArtists = $state<string[]>([]);
  let editAlbum = $state('');
  let editGenre = $state('');
  let editDate = $state('');
  let editTrackNumber = $state('');
  let editDiscNumber = $state('');
  let editLabel = $state('');
  let aiCleaning = $state(false);
  let aiError: string | null = $state(null);

  let rowEl: HTMLElement | undefined = $state();

  let sourceUrl = $derived(
    track.references.find((r) => r.ref_type === 'Source' && r.external_url)?.external_url ?? null,
  );
  let isPartialMatch = $derived(track.validation_reason === 'metadata_partial_match');
  let isDrmProtected = $derived(track.validation_reason === 'soundcloud_drm_protected');
  let isLengthMismatch = $derived(track.validation_reason === 'audio_duration_mismatch');
  let showsCandidates = $derived(isPartialMatch || isDrmProtected);

  // Metadata matches are looked up ahead of time by the server.
  let lookup = $derived(matchLookup.get(track.id));
  let matchCandidates = $derived(
    isDrmProtected ? versions : lookup && lookup !== 'failed' ? lookup.candidates : [],
  );

  // Best first. The first one is the suggestion, the rest sit behind a toggle.
  let ranked = $derived([...matchCandidates].sort((a, b) => b.score - a.score));
  let topMatch = $derived(ranked[0] ?? null);
  let otherMatches = $derived(ranked.slice(1));
  // Waiting on an answer: the slot holds its final height so nothing below jumps.
  let looking = $derived(
    isDrmProtected
      ? versionsLoading || !versionsRequested
      : !lookup || (lookup !== 'failed' && lookup.state === 'searching'),
  );

  // The one primary action: apply the suggestion while there is one to apply,
  // otherwise file the song as it is.
  let primary = $derived.by(() => {
    if (isDrmProtected)
      return topMatch
        ? { kind: 'pick' as const, label: 'Download this version' }
        : { kind: 'find' as const, label: 'Find another version' };
    if (isPartialMatch && (looking || topMatch))
      return { kind: 'pick' as const, label: 'Use this match', disabled: !topMatch };
    return { kind: 'add' as const, label: 'Add to library' };
  });

  // Filled when the form opens, so a refresh behind it never overwrites typing.
  function fillEdit() {
    editTitle = track.title;
    editArtists = track.artists.map((a) => a.name);
    editAlbum = track.album?.title ?? '';
    editGenre = track.genre ?? '';
    editDate = dateOnly(track.date);
    editTrackNumber = track.track_number?.toString() ?? '';
    editDiscNumber = track.disc_number?.toString() ?? '';
    editLabel = track.label ?? '';
    aiError = null;
  }

  // Ask for matches while the row is on, or close to, the screen.
  $effect(() => {
    if (!rowEl || !showsCandidates || isDrmProtected) return;
    const row = rowEl;
    const { id } = track;
    let leave: (() => void) | undefined;
    const io = new IntersectionObserver(
      (entries) => {
        leave?.();
        leave = entries.at(-1)?.isIntersecting ? matchLookup.watch(id, row) : undefined;
      },
      { rootMargin: '300px' },
    );
    io.observe(row);
    return () => {
      io.disconnect();
      leave?.();
    };
  });

  // 'e' to edit / Escape to close, only while hovered / editing.
  let hovered = $state(false);
  $effect(() => {
    if (!hovered || editing) return;
    function onKeydown(e: KeyboardEvent) {
      const tgt = e.target as HTMLElement;
      if (tgt.tagName === 'INPUT' || tgt.tagName === 'TEXTAREA' || tgt.tagName === 'SELECT') return;
      if (e.key === 'e') {
        e.preventDefault();
        startEdit();
      }
    }
    document.addEventListener('keydown', onKeydown);
    return () => document.removeEventListener('keydown', onKeydown);
  });
  $effect(() => {
    if (!editing) return;
    function onKeydown(e: KeyboardEvent) {
      // An open form on a hidden tab keeps what was typed.
      if (e.key === 'Escape' && rowEl?.offsetParent) {
        e.preventDefault();
        editing = false;
      }
    }
    document.addEventListener('keydown', onKeydown);
    return () => document.removeEventListener('keydown', onKeydown);
  });

  onMount(() => { if (startEditing) startEdit(); });

  async function searchVersions() {
    if (versionsLoading) return;
    versionsRequested = true;
    versionsLoading = true;
    versionsError = null;
    try {
      versions = await getVersions(track.id);
    } catch (e: unknown) {
      versionsError = failure('search for other versions', e, false);
    } finally {
      versionsLoading = false;
    }
  }

  function startEdit() {
    if (busy) return;
    fillEdit();
    editing = true;
  }

  // Runs one decision. The button goes working, then done, and only then does the
  // page remove the row. A failure keeps the row and says why.
  async function decide(key: string, failed: string, run: () => Promise<void>) {
    if (busy) return;
    busy = { key, phase: 'working' };
    actionError = null;
    try {
      await run();
    } catch (e: unknown) {
      busy = null;
      actionError = failure(failed, e);
      return;
    }
    busy = { key, phase: 'done' };
    await new Promise((resolve) => setTimeout(resolve, 420));
    onResolved?.(track.id);
  }

  async function approve() {
    if (!onApprove) return;
    const patch: PatchValidationBody = {};
    if (editing) {
      const t = editTitle.trim();
      if (t && t !== track.title) patch.title = t;
      const origArtists = track.artists.map((a) => a.name);
      if (JSON.stringify(editArtists) !== JSON.stringify(origArtists) && editArtists.length > 0)
        patch.artists = editArtists;
      const al = editAlbum.trim();
      if (al !== (track.album?.title ?? '')) patch.album_title = al || undefined;
      const g = editGenre.trim();
      if (g !== (track.genre ?? '')) patch.genre = g || undefined;
      const d = editDate.trim();
      if (d !== dateOnly(track.date)) patch.date = d || undefined;
      const tn = parseInt(editTrackNumber);
      if (!isNaN(tn) && tn !== track.track_number) patch.track_number = tn;
      const dn = parseInt(editDiscNumber);
      if (!isNaN(dn) && dn !== track.disc_number) patch.disc_number = dn;
      const lb = editLabel.trim();
      if (lb !== (track.label ?? '')) patch.label = lb || undefined;
    }
    if (isDrmProtected) {
      // Nothing is downloaded yet, so saving needs a version to download from.
      const url = topMatch && providerUrl(topMatch);
      if (!url) throw new Error('no provider_url');
      patch.provider_url = url;
    }
    await onApprove(track.id, patch);
  }

  async function reject() {
    if (!onReject) return;
    await onReject(track.id);
  }

  // Ask the AI backend to clean the messy title/artists into a review-ready
  // suggestion, then fill the edit form with it. Non-destructive: the user still
  // reviews and saves. Errors surface inline (e.g. AI not configured) without
  // touching the fields.
  async function aiClean() {
    aiCleaning = true;
    aiError = null;
    try {
      const res = await cleanTrackWithAI(track.id, { title: editTitle, artists: editArtists });
      editTitle = res.title;
      editArtists = res.artists;
    } catch (e: unknown) {
      aiError = failure('clean up the title and artists', e);
    } finally {
      aiCleaning = false;
    }
  }

  async function selectCandidate(candidate: MatchCandidateDto) {
    if (!onApprove) return;
    const patch: PatchValidationBody = {};
    if (isDrmProtected) {
      const url = providerUrl(candidate);
      if (!url) throw new Error('no downloadable source');
      patch.provider_url = url;
    } else {
      patch.title = candidate.title;
      patch.artists = candidate.artists.map((a) => a.name);
      patch.album_title = candidate.album?.title ?? undefined;
      patch.genre = candidate.genre ?? undefined;
      patch.date = candidate.date ?? undefined;
      patch.track_number = candidate.track_number ?? undefined;
      patch.disc_number = candidate.disc_number ?? undefined;
      patch.label = candidate.label ?? undefined;
    }
    await onApprove(track.id, patch);
  }

  // ── Display helpers ────────────────────────────────────────────────────────
  function dateOnly(d: string | null | undefined): string {
    return d ? d.split('T')[0] : '';
  }
  function year(d: string | null | undefined): string | null {
    return d?.match(/^\d{4}/)?.[0] ?? null;
  }
  function dur(seconds: number | null | undefined): string | null {
    if (!seconds) return null;
    const m = Math.floor(seconds / 60);
    const s = seconds % 60;
    return `${m}:${s.toString().padStart(2, '0')}`;
  }
  function names(artists: { name: string }[]): string {
    return artists.map((a) => a.name).join(', ');
  }
  function providerName(p: string): string {
    return platformLabel(p.replace(/_/g, ''));
  }
  function sureness(c: MatchCandidateDto): string {
    const sure = `${Math.round(c.score * 100)}% sure`;
    return c.provider === 'acoustid' ? `${sure} by sound` : sure;
  }
  function providerUrl(c: MatchCandidateDto): string | null {
    return c.references.find((r) => r.ref_type === 'Provider' && r.external_url)?.external_url ?? null;
  }
  function candProviderUrl(c: MatchCandidateDto): string | null {
    return c.references?.find((r) => r.external_url)?.external_url ?? null;
  }

  type Field = 'title' | 'artists' | 'album' | 'date' | 'genre' | 'track' | 'disc' | 'label';
  const fieldWords: Record<Field, string> = {
    title: 'title',
    artists: 'artists',
    album: 'album',
    date: 'release date',
    genre: 'genre',
    track: 'track number',
    disc: 'disc number',
    label: 'label',
  };

  /** What choosing this metadata match would overwrite on the song. */
  function changedFields(c: MatchCandidateDto): Set<Field> {
    const out = new Set<Field>();
    if (isDrmProtected) return out;
    if (c.title && c.title !== track.title) out.add('title');
    const cand = names(c.artists);
    if (cand && cand !== names(track.artists)) out.add('artists');
    if (c.album?.title && c.album.title !== (track.album?.title ?? '')) out.add('album');
    if (c.date && dateOnly(c.date) !== dateOnly(track.date)) out.add('date');
    if (c.genre && c.genre !== (track.genre ?? '')) out.add('genre');
    if (c.track_number != null && c.track_number !== track.track_number) out.add('track');
    if (c.disc_number != null && c.disc_number !== track.disc_number) out.add('disc');
    if (c.label && c.label !== (track.label ?? '')) out.add('label');
    return out;
  }
  function changeText(changed: Set<Field>): string {
    if (isDrmProtected) return 'Downloads the audio from here.';
    if (changed.size === 0) return 'Nothing to change on this track.';
    const words = [...changed].map((f) => fieldWords[f]);
    const list =
      words.length === 1 ? words[0] : `${words.slice(0, -1).join(', ')} and ${words[words.length - 1]}`;
    return `Changes the ${list}.`;
  }

  let coverSrc = $derived(track.cover && /^(https?:\/\/|\/)/.test(track.cover) ? track.cover : null);
  let songMeta = $derived(
    [track.album?.title, year(track.date), dur(track.duration)].filter((x): x is string => !!x),
  );
</script>

{#snippet act(
  key: string,
  label: string,
  working: string,
  done: string,
  cls: string,
  run: () => Promise<void>,
  failed: string,
)}
  {@const phase = busy?.key === key ? busy.phase : 'idle'}
  <button
    type="button"
    class={cls}
    class:locked={busy !== null && busy.key !== key}
    aria-busy={phase === 'working'}
    aria-disabled={(busy !== null && busy.key !== key) || undefined}
    onclick={() => decide(key, failed, run)}
  >
    {#key phase}
      <span class="act-in" in:fly={{ y: 4, duration: duration(150) }}>
        {#if phase === 'working'}
          <i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>{working}
        {:else if phase === 'done'}
          <i class="pxi pxi-check" aria-hidden="true"></i>{done}
        {:else}
          {label}
        {/if}
      </span>
    {/key}
  </button>
{/snippet}

{#snippet findButton()}
  <button
    type="button"
    class="btn-primary"
    aria-busy={versionsLoading}
    aria-disabled={versionsLoading || undefined}
    onclick={searchVersions}
  >Find another version</button>
{/snippet}

{#snippet matchBody(c: MatchCandidateDto, tail?: string)}
  {@const purl = candProviderUrl(c)}
  {@const changed = changedFields(c)}
  {@const cArtists = names(c.artists)}
  <p class="m-title">
    {#if purl}
      <a href={purl} target="_blank" rel="noopener noreferrer">{c.title}</a>
    {:else}
      {c.title}
    {/if}
  </p>
  <p class="m-meta">
    {#if cArtists}<span class:changed={changed.has('artists')}>{cArtists}</span>{/if}
    {#if c.album?.title}<span class:changed={changed.has('album')}>{c.album.title}</span>{/if}
    {#if year(c.date)}<span class:changed={changed.has('date')}>{year(c.date)}</span>{/if}
    {#if dur(c.duration)}<span>{dur(c.duration)}</span>{/if}
    {#if tail}<span class="tail">{tail}</span>{/if}
  </p>
  <p class="m-changes">{changeText(changed)}</p>
{/snippet}

{#snippet searchAgain()}
  <button type="button" class="quiet toggle" onclick={() => matchLookup.searchAgain(track.id)}>Search again</button>
{/snippet}

<div
  class="row"
  class:flat={!showsCandidates && !editing}
  class:editing
  bind:this={rowEl}
  role="group"
  aria-label={track.title}
  onmouseenter={() => (hovered = true)}
  onmouseleave={() => (hovered = false)}
>
  <div class="cover-wrap vcover">
    <PixelCover src={coverSrc} seed="track:{track.id}" />
  </div>

  <div class="body">
    <div class="song">
      {#if sourceUrl}
        <a class="title" href={sourceUrl} target="_blank" rel="noopener noreferrer">{track.title}</a>
      {:else}
        <span class="title">{track.title}</span>
      {/if}
      <p class="song-meta">
        <span>{names(track.artists) || 'Unknown artist'}</span>
        {#each songMeta as part}<span>{part}</span>{/each}
      </p>
    </div>

    {#if actionError}
      <p class="error row-error" role="alert" transition:slide={{ duration: duration(160) }}>{actionError}</p>
    {/if}

    {#if isLengthMismatch && !editing}
      <p class="note">The downloaded audio is a different length from the track. Listen before adding it.</p>
    {/if}

    {#if editing}
      <div class="edit-form" transition:slide={{ duration: duration(200) }}>
        <div class="field">
          <label for="edit-title-{track.id}">Title</label>
          <input id="edit-title-{track.id}" type="text" bind:value={editTitle} />
        </div>
        <div class="field" role="group" aria-labelledby="edit-artists-{track.id}">
          <span class="lbl" id="edit-artists-{track.id}">Artists</span>
          <ArtistMultiSelect value={editArtists} onChange={(n) => (editArtists = n)} />
        </div>
        <button type="button" class="btn-secondary btn-sm ai-clean" onclick={aiClean} disabled={aiCleaning}>
          {#if aiCleaning}
            <i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>
          {/if}
          Clean up title and artists
        </button>
        {#if aiError}
          <p class="error" role="alert">{aiError}</p>
        {/if}
        <div class="field">
          <label for="edit-album-{track.id}">Album</label>
          <input id="edit-album-{track.id}" type="text" bind:value={editAlbum} />
        </div>
        <div class="field-row">
          <div class="field">
            <label for="edit-genre-{track.id}">Genre</label>
            <input id="edit-genre-{track.id}" type="text" bind:value={editGenre} />
          </div>
          <div class="field">
            <label for="edit-date-{track.id}">Release date</label>
            <input id="edit-date-{track.id}" type="text" bind:value={editDate} placeholder="YYYY-MM-DD" />
          </div>
          <div class="field narrow">
            <label for="edit-tn-{track.id}">Track</label>
            <input id="edit-tn-{track.id}" bind:value={editTrackNumber} type="number" min="1" />
          </div>
          <div class="field narrow">
            <label for="edit-dn-{track.id}">Disc</label>
            <input id="edit-dn-{track.id}" bind:value={editDiscNumber} type="number" min="1" />
          </div>
        </div>
        <div class="field">
          <label for="edit-label-{track.id}">Label</label>
          <input id="edit-label-{track.id}" type="text" bind:value={editLabel} />
        </div>
        {#if isDrmProtected}
          <p class="form-note">
            {#if topMatch}
              Saving downloads "{topMatch.title}" from {providerName(topMatch.provider)}.
            {:else}
              Find another version to save these changes.
            {/if}
          </p>
        {/if}
      </div>
    {:else if showsCandidates && (!isDrmProtected || versionsRequested)}
      <div transition:slide={{ duration: duration(200) }}>
        <div class="match" class:reserve={looking} class:bare={!topMatch && !looking}>
          {#if looking}
            <p class="m-head">{isDrmProtected ? 'Searching Spotify and YouTube' : 'Looking for a match'}</p>
            <span class="sk sk-a"></span>
            <span class="sk sk-b"></span>
            <span class="sk sk-c"></span>
          {:else if versionsError}
            <p class="error">{versionsError}</p>
            <button type="button" class="quiet find" onclick={searchVersions}>Try again</button>
          {:else if !topMatch}
            <div class="m-headline">
              <p class="m-head">
                {#if isDrmProtected}
                  No other version found
                {:else if lookup === 'failed'}
                  Couldn't look for matches. Trying again.
                {:else if lookup?.state === 'unavailable'}
                  The music databases are busy. Trying again.
                {:else}
                  No match found
                {/if}
              </p>
              {#if !isDrmProtected && lookup !== 'failed' && lookup?.state === 'ready'}
                {@render searchAgain()}
              {/if}
            </div>
          {:else}
            <div class="m-headline">
              <p class="m-head">
                {isDrmProtected ? 'Best other version' : 'Suggested match'}
                {#if !isDrmProtected}
                  <span class="score">{sureness(topMatch)}</span>
                {:else if topMatch.provider}
                  <span class="score">{providerName(topMatch.provider)}</span>
                {/if}
              </p>
              {#if otherMatches.length > 0}
                <button
                  type="button"
                  class="quiet toggle"
                  aria-expanded={showOthers}
                  onclick={() => (showOthers = !showOthers)}
                >
                  {otherMatches.length} more
                  <i class="pxi {showOthers ? 'pxi-chevron-up' : 'pxi-chevron-down'}" aria-hidden="true"></i>
                </button>
              {:else if !isDrmProtected}
                {@render searchAgain()}
              {/if}
            </div>
            {@render matchBody(topMatch)}
          {/if}
        </div>
      </div>

      {#if showOthers && otherMatches.length > 0}
        <ul class="others" transition:slide={{ duration: duration(200) }}>
          {#each otherMatches as candidate, i (i + candidate.title + candidate.provider + candidate.score)}
            <li class="other">
              <div class="other-main">
                {@render matchBody(candidate, isDrmProtected ? providerName(candidate.provider) : sureness(candidate))}
              </div>
              {@render act(
                `cand:${i}`,
                isDrmProtected ? 'Download' : 'Use this',
                'Adding',
                'Added',
                'btn-secondary btn-sm',
                () => selectCandidate(candidate),
                isDrmProtected ? 'download this version' : 'apply this match',
              )}
            </li>
          {/each}
          {#if !isDrmProtected}
            <li class="other">{@render searchAgain()}</li>
          {/if}
        </ul>
      {/if}
    {/if}
  </div>

  <div class="decide">
    {#if editing}
      {#if onApprove}
        {#if primary.kind === 'find'}
          {@render findButton()}
        {:else}
          {@render act('save', isDrmProtected ? 'Save and download' : 'Save and add', 'Saving', 'Added', 'btn-primary', approve, 'save this track')}
        {/if}
      {/if}
      <div class="quiet-row">
        <button type="button" class="quiet" class:locked={busy !== null} onclick={() => !busy && (editing = false)}>Cancel</button>
      </div>
    {:else}
      {#if onApprove}
        {#if primary.kind === 'pick' && topMatch}
          {@render act(
            'primary',
            primary.label,
            'Adding',
            'Added',
            'btn-primary',
            () => selectCandidate(topMatch),
            isDrmProtected ? 'download this version' : 'apply this match',
          )}
        {:else if primary.kind === 'find'}
          {@render findButton()}
        {:else if primary.kind === 'pick'}
          <button type="button" class="btn-primary" aria-disabled="true">{primary.label}</button>
        {:else}
          {@render act('primary', primary.label, 'Adding', 'Added', 'btn-primary', approve, 'add this track')}
        {/if}
      {/if}
      <div class="quiet-row">
        {#if onApprove && primary.kind === 'pick' && !isDrmProtected}
          {@render act('keep', 'Keep as it is', 'Adding', 'Added', 'quiet', approve, 'add this track')}
        {/if}
        <button type="button" class="quiet" class:locked={busy !== null} onclick={startEdit} title="Edit (e)">Edit</button>
        {#if onReject}
          {@render act('reject', 'Remove', 'Removing', 'Removed', 'quiet remove', reject, 'remove this track')}
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  /* One song: cover, what it is and what could change, then the decision. */
  .row {
    display: grid;
    grid-template-columns: 56px minmax(0, 1fr) 204px;
    column-gap: 16px;
    align-items: start;
    padding: 20px 0;
    border-bottom: 1px solid var(--border-soft);
  }
  .vcover {
    width: 56px;
    height: 56px;
  }
  /* No suggestion to show: the decision sits on the song's own line. */
  .row.flat { grid-template-columns: 56px minmax(0, 1fr) auto; align-items: center; }
  .row.flat .decide { flex-direction: row; align-items: center; gap: 8px; }
  .row.flat .decide :global(.btn-primary) { width: auto; min-width: 140px; }
  .body {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .song { min-width: 0; }
  .title {
    display: block;
    font-size: 15px;
    font-weight: 600;
    line-height: 1.35;
    color: var(--text-bright);
    text-decoration: none;
    overflow-wrap: anywhere;
  }
  a.title:hover { text-decoration: underline; text-decoration-color: var(--border-heavy); }
  .song-meta,
  .m-meta {
    display: flex;
    flex-wrap: wrap;
    margin: 2px 0 0;
    font-size: 13px;
    line-height: 1.45;
    font-variant-numeric: tabular-nums;
    color: var(--muted);
  }
  .song-meta > :global(span + span)::before,
  .m-meta > :global(span + span)::before {
    content: '·';
    margin: 0 8px;
    color: var(--muted-2);
  }
  .note {
    margin: 0;
    font-size: 13px;
    line-height: 1.45;
    color: var(--warning);
  }

  /* Suggested match: a fixed-height slot, so rows do not move when it loads. */
  .match {
    min-height: 0;
    padding-left: 14px;
    border-left: 2px solid var(--border-strong);
    transition: min-height var(--motion-normal) var(--ease-out);
  }
  @media (prefers-reduced-motion: reduce) {
    .match { transition: none; }
  }
  .match.reserve { min-height: 88px; }
  .match.bare { border-left-color: transparent; }
  .m-headline {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
  }
  .m-head {
    margin: 0 0 4px;
    font-size: 13px;
    line-height: 1.45;
    color: var(--muted);
  }
  .score { margin-left: 8px; font-variant-numeric: tabular-nums; color: var(--muted-2); }
  .m-title {
    margin: 0;
    font-size: 14px;
    font-weight: 500;
    line-height: 1.4;
    color: var(--text-bright);
    overflow-wrap: anywhere;
  }
  .m-title a { color: inherit; text-decoration: none; }
  .m-title a:hover { text-decoration: underline; text-decoration-color: var(--border-heavy); }
  .m-meta span.changed { color: var(--text-bright); }
  .m-meta span.tail { color: var(--muted-2); }
  .m-changes {
    margin: 4px 0 0;
    font-size: 13px;
    line-height: 1.45;
    color: var(--muted-2);
  }
  .sk { display: block; height: 12px; margin-top: 8px; }
  .sk-a { width: 55%; height: 14px; }
  .sk-b { width: 38%; }
  .sk-c { width: 30%; }
  .find { margin-top: 6px; }
  .form-note { margin: 0; font-size: 13px; line-height: 1.45; color: var(--muted); }

  .others {
    list-style: none;
    margin: -4px 0 0;
    padding: 0 0 0 16px;
  }
  .other {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 12px 0;
    border-top: 1px solid var(--border-soft);
  }
  .other-main { min-width: 0; }
  .other .m-title { font-size: 14px; font-weight: 500; }
  .other .m-changes { margin-top: 2px; }

  /* The decision: one solid button, the rest quiet text. */
  .decide {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .decide :global(.btn-primary) {
    width: 100%;
    min-height: 40px;
    overflow: hidden;
  }
  .btn-primary[aria-disabled='true'] { opacity: 0.45; cursor: default; }
  .btn-primary[aria-disabled='true']:hover { background: var(--text-bright); }
  .quiet-row {
    display: flex;
    flex-wrap: wrap;
    gap: 0 4px;
  }
  .quiet {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-height: 32px;
    padding: 0 8px;
    margin-left: -8px;
    border: 0;
    border-radius: var(--radius-chip);
    background: none;
    color: var(--muted);
    font: inherit;
    font-size: 13px;
    cursor: pointer;
  }
  .quiet-row .quiet { margin-left: 0; }
  .quiet:hover { color: var(--text-bright); background: var(--surface-2); }
  .quiet.remove:hover { color: var(--error); }
  .quiet .pxi { font-size: 16px; }
  .toggle { margin-left: 0; margin-right: -8px; flex-shrink: 0; }

  .decide button.locked,
  .other button.locked { opacity: 0.45; cursor: default; }
  .act-in { display: inline-flex; align-items: center; gap: 8px; }
  .quiet .act-in { gap: 4px; }

  .error {
    margin: 0;
    font-size: 13px;
    line-height: 1.45;
    color: var(--error);
    overflow-wrap: anywhere;
  }

  /* Edit form */
  .edit-form {
    display: flex;
    flex-direction: column;
    gap: 14px;
    max-width: 620px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    flex: 1;
  }
  .field.narrow { max-width: 96px; }
  .field label,
  .lbl {
    font-size: 13px;
    color: var(--muted);
  }
  .field-row {
    display: flex;
    flex-wrap: wrap;
    gap: 14px;
  }
  .ai-clean { align-self: flex-start; }

  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .row {
      grid-template-columns: 48px minmax(0, 1fr);
      column-gap: 14px;
      padding: 18px 0;
    }
    .vcover { width: 48px; height: 48px; }
    .row.flat { grid-template-columns: 48px minmax(0, 1fr); align-items: start; }
    .row.flat .decide { flex-direction: column; align-items: stretch; gap: 6px; }
    .row.flat .decide :global(.btn-primary) { width: 100%; }
    .decide {
      grid-column: 1 / -1;
      margin-top: 14px;
    }
    .decide :global(.btn-primary) { min-height: 44px; }
    .quiet-row { justify-content: space-between; }
    .quiet { min-height: 44px; padding: 0 12px; margin-left: 0; }
    .quiet-row .quiet { flex: 1; justify-content: center; }
    .match.reserve { min-height: 132px; }
    .other { flex-wrap: wrap; gap: 8px; }
    .other-main { flex-basis: 100%; }
    .other :global(.btn-secondary) { min-height: 44px; margin-left: auto; }
    .field.narrow { max-width: none; }
    .field-row .field { flex: 1 1 120px; }
    .ai-clean { min-height: 44px; }
    .find { min-height: 44px; }
  }
</style>
