<script lang="ts">
  import { collapse, slideIndicator } from '../motion';
  import { platformLabel } from '../library/platform';
  import ConfirmBar from './ConfirmBar.svelte';
  import { clock, joinList, plural } from './format';
  import type { DuplicateCandidateDto, DuplicateGroupDto } from '../types';

  interface Props {
    group: DuplicateGroupDto;
    /** Unique per group; names the radio group. */
    groupId: string;
    targetId: number;
    busy: boolean;
    onchoose: (id: number) => void;
    onmerge: () => Promise<void>;
    onignore: () => Promise<void>;
    onexclude: (id: number) => Promise<void>;
  }

  let { group, groupId, targetId, busy, onchoose, onmerge, onignore, onexclude }: Props = $props();

  type Pending = { kind: 'merge' } | { kind: 'ignore' } | { kind: 'exclude'; id: number };
  let pending: Pending | null = $state(null);

  type Column = { label: string; text: boolean; values: (string | null)[] };

  const asNumber = (label: string, pick: (c: DuplicateCandidateDto) => number): Column => ({
    label,
    text: false,
    values: group.candidates.map(c => String(pick(c))),
  });
  const asText = (label: string, pick: (c: DuplicateCandidateDto) => string | null): Column => ({
    label,
    text: true,
    values: group.candidates.map(c => pick(c) || null),
  });

  // Only columns with something to compare are shown.
  let columns = $derived.by(() => {
    const year = (c: DuplicateCandidateDto) => c.date?.slice(0, 4) ?? null;
    const all: Column[] = group.entity_type === 'artist'
      ? [asNumber('Tracks', c => c.track_count), asNumber('Albums', c => c.album_count), asNumber('Links', c => c.reference_count)]
      : group.entity_type === 'album'
        ? [asText('Artist', c => c.artists.join(', ')), asNumber('Tracks', c => c.track_count), asText('Year', year), asNumber('Links', c => c.reference_count)]
        : [
            asText('Artist', c => c.artists.join(', ')),
            asText('Album', c => c.album_title),
            asText('Year', year),
            asText('Length', c => clock(c.duration)),
            asText('Quality', c => (c.quality_value == null ? null : String(c.quality_value))),
            asNumber('Links', c => c.reference_count),
          ];
    return all.filter(column => column.values.some(value => value != null && value !== '0'));
  });

  let canLeaveOut = $derived(group.candidates.length > 2);
  let template = $derived([
    '44px',
    'minmax(0, 2.2fr)',
    ...columns.map(column => (column.label === 'Artist' || column.label === 'Album' ? 'minmax(0, 1.3fr)' : '64px')),
    ...(canLeaveOut ? ['84px'] : []),
  ].join(' '));

  let target = $derived(group.candidates.find(c => c.id === targetId));
  let sources = $derived(group.candidates.filter(c => c.id !== targetId));

  let effect = $derived.by(() => {
    if (!target) return '';
    const others = sources.length === 1 ? 'The other one is' : `The other ${sources.length} are`;
    if (group.entity_type === 'track') {
      return `${others} removed. The better recording stays, and playlists and links from every copy are combined.`;
    }
    const sum = (pick: (c: DuplicateCandidateDto) => number) => sources.reduce((total, c) => total + pick(c), 0);
    const moved = [
      [sum(c => c.track_count), 'track'],
      [sum(c => c.album_count), 'album'],
      [sum(c => c.reference_count), 'link'],
    ]
      .filter(([n]) => (n as number) > 0)
      .map(([n, noun]) => plural(n as number, noun as string));
    return moved.length
      ? `${others} removed. What they have moves to “${target.name}”: ${joinList(moved)}.`
      : `${others} removed.`;
  });

  let confirm = $derived.by(() => {
    if (!pending || !target) return null;
    const count = group.candidates.length;
    if (pending.kind === 'merge') {
      const what = sources.length === 1 ? `“${sources[0].name}”` : `the other ${sources.length}`;
      return {
        message: `Merge ${what} into “${target.name}”? This can't be undone.`,
        label: 'Merge',
        busy: 'Merging…',
        danger: true,
      };
    }
    if (pending.kind === 'ignore') {
      return {
        message: `Mark ${count === 2 ? 'these two' : `all ${count}`} as different from each other? You can undo this under “Marked as different”.`,
        label: 'Mark as different',
        busy: 'Saving…',
        danger: false,
      };
    }
    const id = pending.id;
    const left = group.candidates.find(c => c.id === id);
    return {
      message: `Leave out “${left?.name}”? It won't be suggested with the other ${count - 1} again. You can undo this under “Marked as different”.`,
      label: 'Leave out',
      busy: 'Saving…',
      danger: false,
    };
  });

  async function confirmPending() {
    const current = pending;
    if (!current) return;
    try {
      if (current.kind === 'merge') await onmerge();
      else if (current.kind === 'ignore') await onignore();
      else await onexclude(current.id);
    } finally {
      pending = null;
    }
  }

  function pick(event: MouseEvent, id: number) {
    if ((event.target as HTMLElement).closest('a, button, input')) return;
    onchoose(id);
  }

  const differs = (column: Column) => new Set(column.values).size > 1;
</script>

<div class="group" role="radiogroup" aria-label="Keep one of {group.candidates.map(c => c.name).join(', ')}" style:--cols={template}>
  <div class="head" aria-hidden="true">
    <span>Keep</span>
    <span>Name</span>
    {#each columns as column (column.label)}
      <span class="hc" class:num={!column.text}>{column.label}</span>
    {/each}
  </div>

  <div class="rows" use:slideIndicator={{ active: '.keep', pseudo: '::before', axis: 'y' }}>
    {#each group.candidates as candidate, index (candidate.id)}
      <div
        class="row"
        class:keep={targetId === candidate.id}
        class:marked={pending?.kind === 'exclude' && pending.id === candidate.id}
        role="presentation"
        out:collapse={{ ms: 200 }}
        onclick={(event) => pick(event, candidate.id)}
      >
        <span class="pick">
          <input
            type="radio"
            name={groupId}
            checked={targetId === candidate.id}
            onchange={() => onchoose(candidate.id)}
            aria-label="Keep {candidate.name}"
          />
        </span>
        <span class="name">{candidate.name}</span>
        <div class="cells">
          {#each columns as column (column.label)}
            {@const value = column.values[index]}
            <span class="cell" class:num={!column.text} class:same={!differs(column)} class:blank={value == null}>
              <span class="cell-label">{column.label}</span>
              <span class="cell-value">{value ?? ''}</span>
            </span>
          {/each}
        </div>
        {#if canLeaveOut}
          <span class="leave">
            <button
              class="btn-ghost btn-sm quiet"
              onclick={() => { pending = { kind: 'exclude', id: candidate.id }; }}
              disabled={busy}
              aria-label="Leave out {candidate.name}"
              title="Not a duplicate of the others"
            >Leave out</button>
          </span>
        {/if}
        {#if candidate.references.length > 0}
          <span class="links">
            {#each candidate.references as reference, i (reference.id ?? `${reference.platform}-${i}`)}
              {#if reference.external_url}
                <a href={reference.external_url} target="_blank" rel="noreferrer">{platformLabel(reference.platform)}</a>
              {:else}
                <span>{platformLabel(reference.platform)}</span>
              {/if}
            {/each}
          </span>
        {/if}
      </div>
    {/each}
  </div>

  <div class="foot">
    {#if confirm}
      <ConfirmBar
        message={confirm.message}
        confirmLabel={confirm.label}
        busyLabel={confirm.busy}
        danger={confirm.danger}
        {busy}
        oncancel={() => { pending = null; }}
        onconfirm={confirmPending}
      />
    {:else}
      <p class="effect">{effect}</p>
      <div class="actions">
        <button class="btn-secondary btn-sm" onclick={() => { pending = { kind: 'ignore' }; }} disabled={busy}>Not duplicates</button>
        <button class="btn-primary btn-sm merge" onclick={() => { pending = { kind: 'merge' }; }} disabled={busy}>
          <span class="merge-label">Merge into “{target?.name}”</span>
        </button>
      </div>
    {/if}
  </div>
</div>

<style>
  .group {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .head,
  .row {
    display: grid;
    grid-template-columns: 44px minmax(0, 1fr) auto;
    column-gap: 0;
  }
  .head {
    padding: 0 8px 4px 12px;
    font-size: 13px;
    color: var(--muted-2);
  }
  .head > span:first-child { text-align: center; }
  .hc { display: none; }

  .rows {
    display: flex;
    flex-direction: column;
  }
  .row {
    position: relative;
    align-items: center;
    min-height: 44px;
    padding: 8px 8px 8px 12px;
    border-top: 1px solid var(--border-soft);
    cursor: pointer;
    transition: background-color var(--motion-fast) var(--ease-out);
  }
  .row:first-child { border-top-color: var(--border); }
  .row:hover { background: var(--surface); }
  .row.keep { background: var(--surface-2); }
  .row.marked { background: var(--surface-2); }
  .row::before {
    content: '';
    position: absolute;
    left: 0;
    top: 6px;
    bottom: 6px;
    width: 2px;
    border-radius: 1px;
    background: var(--accent);
    opacity: 0;
  }
  .row.keep::before { opacity: 1; }

  .pick {
    display: flex;
    align-items: center;
    justify-content: center;
    align-self: start;
    min-height: 28px;
  }
  .pick input { margin: 0; }
  .name {
    min-width: 0;
    font-size: 14px;
    line-height: 1.4;
    color: var(--text-bright);
    overflow-wrap: anywhere;
  }

  .cells {
    grid-column: 2 / -1;
    display: flex;
    flex-wrap: wrap;
    gap: 0 14px;
    margin-top: 2px;
    font-size: 13px;
  }
  .cell { color: var(--text-bright); font-variant-numeric: tabular-nums; }
  .cell.same { color: var(--muted-2); }
  .cell.blank { display: none; }
  .cell-label { color: var(--muted-2); margin-right: 4px; }

  .leave { grid-column: 3; grid-row: 1; }
  .leave .quiet {
    border-color: transparent;
    color: var(--muted-2);
  }
  .leave .quiet:hover:not(:disabled) { color: var(--text-bright); }
  .links {
    grid-column: 2 / -1;
    display: flex;
    flex-wrap: wrap;
    gap: 0 5px;
    margin-top: 4px;
    font-size: 13px;
    line-height: 1.5;
    color: var(--muted-2);
    overflow-wrap: normal;
  }
  .links > :not(:last-child)::after {
    content: ',';
    display: inline-block;
    margin-left: 0;
  }
  .links a { color: var(--muted); text-decoration: underline; text-decoration-color: var(--border-heavy); text-underline-offset: 2px; }
  .links a:hover { color: var(--accent); text-decoration-color: currentColor; }

  .foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px 16px;
    margin-top: 10px;
    min-height: 36px;
  }
  .effect {
    flex: 1 1 280px;
    margin: 0;
    font-size: 13px;
    line-height: 1.45;
    color: var(--muted);
    overflow-wrap: anywhere;
  }
  .actions {
    white-space: normal;
    display: flex;
    align-items: center;
    gap: 8px;
    margin-left: auto;
    max-width: 100%;
  }
  .merge { min-width: 0; }
  .merge-label {
    min-width: 0;
    max-width: 26ch;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  @media (min-width: 861px) {
    .head,
    .row {
      grid-template-columns: var(--cols);
    }
    .head > span:first-child { text-align: center; }
    .hc { display: block; }
    .head .num, .cell.num { text-align: right; }
    .cells { display: contents; }
    .cell { padding-left: 12px; }
    .cell.blank { display: block; }
    .cell-label {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip-path: inset(50%);
      white-space: nowrap;
    }
    .cell.num { padding-right: 4px; }
    .head > span:nth-child(n + 2) { padding-left: 12px; }
    .head > .num { padding-right: 4px; }
    .head > span:nth-child(2) { padding-left: 0; }
    .leave { grid-column: auto; grid-row: auto; text-align: right; }
    .links { grid-column: 2 / -1; margin-top: 4px; }
  }
</style>
