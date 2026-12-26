<script lang="ts">
  import { untrack } from 'svelte';
  import { getStructuralFindings } from '../api';
  import { platformLabel } from '../library/platform';
  import type { StructuralFindingDto, StructuralFindingEntityDto } from '../types';
  import LinkModes, { type LinkMode } from './LinkModes.svelte';
  import Skeleton from './Skeleton.svelte';

  let { active, mode, onmode, onOpenInLibrary }: {
    active: boolean;
    mode: LinkMode;
    onmode: (next: LinkMode) => void;
    onOpenInLibrary?: (tab: 'artists' | 'albums', id: number) => void;
  } = $props();

  type Kind = StructuralFindingDto['kind'];
  const kinds: { value: Kind; title: string; note: string }[] = [
    {
      value: 'conflicting_reference',
      title: 'One link on several items',
      note: 'These share the same online page. Either they are the same thing and should be merged, or one of them has the wrong link.',
    },
    {
      value: 'multiple_platform_references',
      title: 'Several links to one site',
      note: 'Each of these has more than one link to the same site. Only one can be right.',
    },
    {
      value: 'platform_url_mismatch',
      title: 'Link filed under the wrong site',
      note: 'The address of each of these links belongs to a different site than the one it is filed under.',
    },
    {
      value: 'track_missing_source_reference',
      title: 'Tracks without a source link',
      note: 'Nothing records where these tracks came from.',
    },
  ];
  const STEP = 25;

  let findings: StructuralFindingDto[] = $state([]);
  let loading = $state(false);
  let error: string | null = $state(null);
  let limits: Record<string, number> = $state({});
  let requestId = 0;

  async function load() {
    const id = ++requestId;
    loading = true;
    error = null;
    try {
      const next = await getStructuralFindings();
      if (id !== requestId) return;
      findings = next;
      limits = {};
    } catch {
      if (id !== requestId) return;
      error = 'Couldn’t check your links.';
    } finally {
      if (id === requestId) loading = false;
    }
  }

  // Reload each time the person comes back to this view.
  $effect(() => {
    if (active) untrack(() => void load());
  });

  let groups = $derived(
    kinds
      .map(kind => ({ ...kind, items: findings.filter(finding => finding.kind === kind.value) }))
      .filter(group => group.items.length > 0),
  );

  const SITES = /\b(YoutubeMusic|Youtube|Spotify|SoundCloud|Bandcamp|MusicBrainz)\b/gi;
  const plain = (text: string) =>
    text.replace(SITES, site => platformLabel(site)).replace(/\breferences\b/g, 'links').replace(/\breference\b/g, 'link');

  type Segment = { text: string; entity?: StructuralFindingEntityDto };

  /** The server's sentence with each named item marked, so it can link to its page. */
  function segments(finding: StructuralFindingDto): Segment[] {
    const result: Segment[] = [];
    let cursor = 0;
    for (const entity of finding.entities) {
      const at = finding.message.indexOf(entity.name, cursor);
      if (at < 0 || !entity.name) continue;
      if (at > cursor) result.push({ text: plain(finding.message.slice(cursor, at)) });
      result.push({ text: entity.name, entity });
      cursor = at + entity.name.length;
    }
    if (cursor < finding.message.length) result.push({ text: plain(finding.message.slice(cursor)) });
    return result;
  }

  const target = (entity: StructuralFindingEntityDto) =>
    onOpenInLibrary && (entity.entity_type === 'artist' || entity.entity_type === 'album') ? entity.entity_type : null;

  function open(event: MouseEvent, entity: StructuralFindingEntityDto) {
    const type = target(entity);
    if (!type || event.metaKey || event.ctrlKey || event.shiftKey || event.button !== 0) return;
    event.preventDefault();
    onOpenInLibrary?.(type === 'artist' ? 'artists' : 'albums', entity.id);
  }

  const more = (kind: string, total: number, all = false) => {
    limits[kind] = all ? total : (limits[kind] ?? STEP) + STEP;
  };
</script>

<div class="toolbar">
  <LinkModes {mode} onselect={onmode} />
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
      <span><button class="btn-secondary btn-sm" onclick={load}>Try again</button></span>
    </div>
  </div>
{:else if loading}
  <Skeleton rows={6} />
{:else if findings.length === 0}
  <div class="empty">
    <i class="pxi pxi-check" aria-hidden="true"></i>
    <p class="empty-title">No link problems</p>
  </div>
{:else}
  {#each groups as group (group.value)}
    {@const limit = Math.min(limits[group.value] ?? STEP, group.items.length)}
    <section>
      <h2>{group.title} <span class="total">{group.items.length}</span></h2>
      <p class="note">{group.note}</p>
      <ul class="problems">
        {#each group.items.slice(0, limit) as finding, i (i)}
          <li>
            {#if finding.kind === 'track_missing_source_reference' && finding.entities.length === 1}
              {finding.entities[0].name}
            {:else}
              {#each segments(finding) as part}
                {#if part.entity && target(part.entity)}
                  <a href="#{target(part.entity) === 'artist' ? 'artists' : 'albums'}/{part.entity.id}" onclick={(event) => open(event, part.entity!)}>{part.text}</a>
                {:else}{part.text}{/if}
              {/each}
            {/if}
          </li>
        {/each}
      </ul>
      {#if limit < group.items.length}
        <div class="more">
          <button class="btn-secondary btn-sm" onclick={() => more(group.value, group.items.length)}>Show {Math.min(STEP, group.items.length - limit)} more</button>
          {#if group.items.length - limit > STEP}
            <button class="btn-ghost btn-sm quiet" onclick={() => more(group.value, group.items.length, true)}>Show all {group.items.length}</button>
          {/if}
        </div>
      {/if}
    </section>
  {/each}
{/if}

<style>
  .toolbar-end { margin-left: auto; }
  section {
    padding: 24px 0 8px;
    border-top: 1px solid var(--border);
  }
  section:first-of-type { border-top: 0; padding-top: 8px; }
  h2 {
    margin: 0 0 4px;
    font-size: 16px;
    font-weight: 600;
    color: var(--text-bright);
  }
  .total {
    margin-left: 6px;
    font-size: 14px;
    font-weight: 400;
    font-variant-numeric: tabular-nums;
    color: var(--muted-2);
  }
  .note {
    margin: 0 0 8px;
    font-size: 14px;
    line-height: 1.45;
    color: var(--muted);
    max-width: 70ch;
  }
  .problems {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .problems li {
    padding: 10px 0;
    border-top: 1px solid var(--border-soft);
    font-size: 14px;
    line-height: 1.45;
    color: var(--text);
    overflow-wrap: anywhere;
  }
  .problems li:first-child { border-top-color: var(--border); }
  .problems a {
    color: var(--text-bright);
    text-decoration: underline;
    text-decoration-color: var(--border-heavy);
    text-underline-offset: 2px;
  }
  .problems a:hover { color: var(--accent); text-decoration-color: currentColor; }
  .more {
    display: flex;
    gap: 8px;
    margin-top: 8px;
  }
  .quiet {
    border-color: transparent;
    color: var(--muted);
  }
</style>
