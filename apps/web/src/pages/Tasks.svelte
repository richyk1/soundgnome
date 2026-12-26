<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { flip } from 'svelte/animate';
  import { slide } from 'svelte/transition';
  import { getTasks, retryTask, cancelTask } from '../lib/api';
  import type { TaskDto } from '../lib/types';
  import StatefulButton from '../lib/StatefulButton.svelte';
  import { collapse, duration, roll } from '../lib/motion';
  import { parseServerTime, formatWhen, formatFull } from '../lib/server-time';
  import { platformLabel } from '../lib/library/platform';

  interface Props {
    onNavigateValidations?: () => void;
  }
  let { onNavigateValidations }: Props = $props();

  type Group = 'running' | 'attention' | 'finished';
  type Entry = { key: string; heading: string } | { key: string; task: TaskDto; group: Group };

  let tasks: TaskDto[] = $state([]);
  let loading = $state(true);
  let loadFailed = $state(false);
  let cancelling: Set<number> = $state(new Set());
  let expanded: Set<number> = $state(new Set());
  let actionErrors: Record<number, string> = $state({});
  let interval: ReturnType<typeof setInterval>;

  async function refresh() {
    try {
      tasks = await getTasks();
      loadFailed = false;
      // Clear cancelling state for tasks that have transitioned to Cancelled/Cancelling
      if (cancelling.size > 0) {
        const resolved = tasks
          .filter((t) => cancelling.has(t.id) && (t.status === 'Cancelled' || t.status === 'Cancelling'))
          .map((t) => t.id);
        if (resolved.length > 0) {
          cancelling = new Set([...cancelling].filter((id) => !resolved.includes(id)));
        }
      }
    } catch {
      // A failed poll keeps what is on screen; only an empty first load says so.
      if (loading) loadFailed = true;
    } finally {
      loading = false;
    }
  }

  function setActionError(id: number, message: string | null) {
    const next = { ...actionErrors };
    if (message) next[id] = message;
    else delete next[id];
    actionErrors = next;
  }

  async function retry(task: TaskDto) {
    await retryTask(task.id);
    await refresh();
  }

  async function handleCancel(task: TaskDto) {
    cancelling = new Set([...cancelling, task.id]);
    setActionError(task.id, null);
    try {
      await cancelTask(task.id);
      await refresh();
    } catch (e) {
      setActionError(task.id, "Couldn't cancel this task. Try again.");
      cancelling = new Set([...cancelling].filter((id) => id !== task.id));
    }
    // Keep in cancelling state until task status reflects cancellation (handled in refresh)
  }

  function toggle(taskId: number) {
    expanded = expanded.has(taskId)
      ? new Set([...expanded].filter((id) => id !== taskId))
      : new Set([...expanded, taskId]);
  }

  onMount(() => {
    refresh();
    interval = setInterval(refresh, 3_000);
  });

  onDestroy(() => clearInterval(interval));

  // ── Reading a task the way a person would ─────────────────────────────────
  /** Drops the server's "custom error: " prefixes. */
  const stripPrefix = (message: string) => message.replace(/^(custom error:\s*)+/i, '').trim();

  const waitText = (seconds: number) => {
    if (seconds < 90) return 'a minute';
    if (seconds < 5400) return `${Math.round(seconds / 60)} minutes`;
    if (seconds >= 72000 && seconds <= 129600) return 'a day';
    if (seconds < 72000) return `${Math.round(seconds / 3600)} hours`;
    return `${Math.round(seconds / 86400)} days`;
  };

  /**
   * What a raw downloader or server message means for the person. The raw text
   * stays available under "Technical details". Unknown messages say so.
   */
  function plain(raw: string): string {
    const m = stripPrefix(raw);
    let hit: RegExpExecArray | null;
    if ((hit = /^(\w[\w ]*?) is rate limiting.*?wait (\d+)s/i.exec(m))) return `${hit[1]} is limiting requests. Try again in ${waitText(+hit[2])}.`;
    if (/Interrupted by a server restart/i.test(m)) return 'Stopped before finishing';
    if (/no Ogg Vorbis stream|region-restricted/i.test(m)) return "Spotify won't provide this track here (restricted in your region, or unavailable).";
    if (/audio key request failed|audio stream open failed|session connect failed/i.test(m)) return "Spotify didn't respond. Try again later.";
    if ((hit = /only (\d+) kbps/i.exec(m))) return `YouTube only has a ${hit[1]} kbps version, which is too low to keep.`;
    if (/Sign in to confirm your age/i.test(m)) return 'YouTube only plays this video to a signed-in account (age restricted).';
    if (/blocked due to the claimed content|blocked.*copyright/i.test(m)) return 'The video is blocked by a copyright claim.';
    if (/Video unavailable/i.test(m)) return 'The video is no longer available.';
    if (/Deadline expired|timed out|timeout/i.test(m)) return 'The download took too long.';
    if ((hit = /UnsupportedFormat\("(\w+)"\)/.exec(m))) return `This kind of file (${hit[1]}) isn't supported yet.`;
    if (/NoTag|no id3 tag/i.test(m)) return "The file has no tags to read.";
    if (/Mp4TagError|FileDecoding|no audio tracks|Failed to read audio tags/i.test(m)) return 'The file is damaged or has no audio.';
    if (/NUL byte|Failed to create library folder/i.test(m)) return "The artist or album name has a character that can't be used in a folder name.";
    if (/No such file or directory|Failed to move file|Failed to stage/i.test(m)) return "The file couldn't be found.";
    if (/^process error$/i.test(m)) return 'The download failed.';
    return 'Something went wrong.';
  }

  /** A track as a person would say it: no file extension, video id or "(Unknown)". */
  const trackName = (raw: string) =>
    raw
      .replace(/\s*\[[\w-]{11}\]\.\w{2,4}$/, '')
      .replace(/\.(opus|m4a|mp3|flac|wav|ogg|webm|aac)$/i, '')
      .replace(/\s+by\s+\(Unknown\)$/i, '')
      .replace(/\s*\(Unknown\)$/i, '')
      .trim() || 'Unknown track';

  /** The raw text, for a bug report. */
  function technical(task: TaskDto): string {
    const lines: string[] = [`Task #${task.id}`];
    if (task.error) lines.push(task.error);
    for (const e of task.stats?.errors ?? []) lines.push(`${e.track}: ${e.reason}`);
    return lines.join('\n');
  }

  function parseLabel(task: TaskDto) {
    const raw = task.label?.trim() ?? '';
    const tagged = /^\[([^\]]+)\]\s*(.*)$/.exec(raw);
    const platform = tagged ? tagged[1] : task.source_platform;
    return {
      name: tagged ? tagged[2] : raw,
      platform: platform ? platformLabel(platform.replace(/[_\s]/g, '')) : null,
    };
  }

  function taskTitle(task: TaskDto) {
    const { name } = parseLabel(task);
    switch (task.task_type) {
      case 'IngestDir': {
        const path = name.replace(/^Ingest:\s*/i, '');
        if (path.includes('_uploads')) return 'Add uploaded files';
        const folder = path.split('/').filter((part) => part && part !== '.').pop();
        return folder && folder !== 'ingest' ? `Add files from ${folder}` : 'Add files from a folder';
      }
      case 'EmbedArtworkBackfill': return 'Embed artwork';
      case 'FingerprintBackfill': return 'Fingerprint library';
      case 'ReferenceAudit': return 'Check source links';
      case 'SyncPlaylist': return name ? `Sync ${name}` : 'Sync playlist';
      case 'SyncArtist': return name ? `Sync ${name}` : 'Sync artist';
      case 'SyncAlbum': return name ? `Sync ${name}` : 'Sync album';
      default: return name ? `Download ${name}` : 'Download track';
    }
  }

  /** The platform, unless the title already says it. */
  function platformNote(task: TaskDto) {
    const { platform } = parseLabel(task);
    return platform && !taskTitle(task).toLowerCase().includes(platform.toLowerCase()) ? platform : null;
  }

  const unit = (task: TaskDto) => (task.task_type === 'IngestDir' ? 'files' : 'tracks');
  const count = (n: number) => n.toLocaleString();
  const fraction = (task: TaskDto) =>
    task.total ? `${count(task.progress)} of ${count(task.total)} ${unit(task)}` : null;
  /** How far along, 0 to 1: the AI pass counts on its own until downloading begins. */
  function share(task: TaskDto) {
    const ai = task.stats?.ai_curation;
    if (ai && ai.total && task.progress === 0) return Math.min(1, ai.processed / ai.total);
    return task.total ? Math.min(1, task.progress / task.total) : 0;
  }
  const hasBar = (task: TaskDto) => task.total != null || task.stats?.ai_curation != null;
  const when = (iso: string | null, precise = true) => {
    const date = parseServerTime(iso);
    return date ? formatWhen(date, { precise }) : '';
  };
  const full = (iso: string | null) => {
    const date = parseServerTime(iso);
    return date ? formatFull(date) : '';
  };

  type Part = { text: string; tone?: 'error' };

  /** What a finished task got done, in a few words. */
  function result(task: TaskDto): Part[] {
    const s = task.stats;
    const parts: Part[] = [];
    if (s?.backfill) {
      const b = s.backfill;
      parts.push({ text: `${count(b.ok)} ${b.kind === 'artwork' ? 'embedded' : 'fingerprinted'}` });
      if (b.skipped > 0) parts.push({ text: `${count(b.skipped)} skipped` });
      if (b.errors > 0) parts.push({ text: `${count(b.errors)} failed`, tone: 'error' });
    } else if (s) {
      if (s.downloaded > 0) parts.push({ text: `${count(s.downloaded)} added` });
      if (s.to_validate > 0) parts.push({ text: `${count(s.to_validate)} to review` });
      if (s.skipped > 0) parts.push({ text: `${count(s.skipped)} skipped` });
      if (s.errors.length > 0) parts.push({ text: `${count(s.errors.length)} failed`, tone: 'error' });
    }
    return parts;
  }

  function summary(task: TaskDto): Part[] {
    if (task.status === 'Cancelled') {
      const at = fraction(task);
      return [{ text: at ? `Cancelled at ${at}` : 'Cancelled' }];
    }
    const parts = result(task);
    return parts.length ? parts : [{ text: 'Nothing new' }];
  }

  /** Where a task that did not finish got to, and when it was last heard from. */
  function problemMeta(task: TaskDto, stopped: boolean) {
    const at = fraction(task);
    const last = when(task.updated_at);
    if (stopped) return [at && `Stopped at ${at}.`, last && `Last update ${last}.`].filter(Boolean).join(' ');
    return [
      task.progress > 0 && at && `Got through ${at}.`,
      last && `${last.charAt(0).toUpperCase()}${last.slice(1)}.`,
    ].filter(Boolean).join(' ');
  }

  /** The server fails whatever a previous run left behind with exactly this error. */
  const isStopped = (task: TaskDto) => task.status === 'Failed' && (task.error?.startsWith('Interrupted by a server restart') ?? false);

  /** Only these can be started again from here. */
  const canRetry = (task: TaskDto) =>
    task.task_type === 'SyncPlaylist' || task.task_type === 'SyncArtist' || task.task_type === 'SyncAlbum' || task.task_type === 'ReferenceAudit';

  /** Where to start a task again when this page can't. */
  function rerunHint(task: TaskDto): string | null {
    if (canRetry(task)) return null;
    switch (task.task_type) {
      case 'IngestDir': return 'Add the files again from Add music.';
      case 'EmbedArtworkBackfill': return 'Run it again under Artwork in Tools.';
      case 'FingerprintBackfill': return 'Run it again under Fingerprints in Tools.';
      default: return 'Start it again from Download.';
    }
  }

  function groupOf(task: TaskDto): Group {
    if (task.status === 'Failed') return 'attention';
    if (task.status === 'Running' || task.status === 'Pending' || task.status === 'Cancelling') return 'running';
    return 'finished';
  }

  // Running first, then what went wrong, then the quiet log. One flat list so a
  // task that finishes slides to its new place instead of jumping.
  const entries = $derived.by<Entry[]>(() => {
    const buckets: Record<Group, TaskDto[]> = { running: [], attention: [], finished: [] };
    for (const task of tasks) buckets[groupOf(task)].push(task);
    const titles: Record<Group, string> = { running: 'Running', attention: 'Needs attention', finished: 'Finished' };
    return (['running', 'attention', 'finished'] as Group[]).flatMap((group) =>
      buckets[group].length === 0
        ? []
        : [
            { key: `heading-${group}`, heading: titles[group] },
            ...buckets[group].map((task) => ({ key: `task-${task.id}`, task, group })),
          ],
    );
  });

  const hasDetails = (task: TaskDto) =>
    (task.stats?.errors.length ?? 0) > 0 || (task.stats?.to_validate ?? 0) > 0;
  const hasMore = (task: TaskDto) => hasDetails(task) || (!!task.error && !isStopped(task));

  function reasonLabel(reason: string | null): string {
    if (reason === 'soundcloud_drm_protected') return 'DRM protected';
    if (reason === 'metadata_partial_match') return 'partial metadata match';
    if (reason === 'metadata_no_match') return 'no metadata match';
    return reason ?? 'needs review';
  }
</script>

{#snippet detailsToggle(id: number, open: boolean)}
  <button
    class="link"
    aria-expanded={open}
    aria-controls="details-{id}"
    onclick={() => toggle(id)}
  >Details<i class="pxi {open ? 'pxi-chevron-up' : 'pxi-chevron-down'}" aria-hidden="true"></i></button>
{/snippet}

<div class="tasks-page">
  <header class="page-header">
    <h1>Activity</h1>
  </header>

  {#if loading}
    <ul class="log" aria-hidden="true">
      {#each [0, 1, 2, 3] as _}
        <li class="entry skeleton"><div class="sk sk-line"></div></li>
      {/each}
    </ul>
  {:else if loadFailed}
    <div class="callout callout-error" role="alert">
      <i class="pxi pxi-square-alert" aria-hidden="true"></i>
      <div class="callout-body">
        <strong>Couldn't load activity.</strong>
        <span>Check that the server is running, then try again.</span>
      </div>
      <button class="btn-secondary btn-sm" onclick={refresh}>Try again</button>
    </div>
  {:else if tasks.length === 0}
    <div class="empty">
      <i class="pxi pxi-bulletlist" aria-hidden="true"></i>
      <p class="empty-title">No activity yet</p>
      <p class="empty-hint">Downloads and syncs you start will show up here.</p>
    </div>
  {:else}
    <ul class="log">
      {#each entries as entry (entry.key)}
        <li
          class="entry"
          class:heading={'heading' in entry}
          class:running={'group' in entry && entry.group === 'running'}
          class:attention={'group' in entry && entry.group === 'attention'}
          class:finished={'group' in entry && entry.group === 'finished'}
          animate:flip={{ duration: duration(220) }}
          out:collapse
        >
          {#if 'heading' in entry}
            <h2>{entry.heading}</h2>
          {:else}
            {@const task = entry.task}
            {@const group = entry.group}
            {@const open = expanded.has(task.id)}
            {@const stopped = isStopped(task)}
            {@const platform = platformNote(task)}

            {#if group === 'finished'}
              <button
                class="row-toggle"
                aria-expanded={open}
                aria-controls="details-{task.id}"
                onclick={() => toggle(task.id)}
              >
                <span class="title">{taskTitle(task)}{#if platform}<span class="platform">{platform}</span>{/if}</span>
                <span class="result">
                  {#each summary(task) as part}<span class="part" class:error-text={part.tone === 'error'}>{part.text}</span>{/each}
                </span>
                <span class="when" title={full(task.updated_at)}>{when(task.updated_at, false)}</span>
                <i class="pxi {open ? 'pxi-chevron-up' : 'pxi-chevron-down'} chevron" aria-hidden="true"></i>
              </button>
            {:else}
              <div class="head">
                <div class="head-text">
                  <h3 class="title">{taskTitle(task)}{#if platform}<span class="platform">{platform}</span>{/if}</h3>
                </div>
                <div class="actions">
                  {#if group === 'running'}
                    <button
                      class="btn-ghost btn-sm"
                      disabled={cancelling.has(task.id) || task.status === 'Cancelling'}
                      onclick={() => handleCancel(task)}
                    >
                      {#if cancelling.has(task.id) || task.status === 'Cancelling'}
                        <i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Cancelling
                      {:else}
                        Cancel
                      {/if}
                    </button>
                  {:else if canRetry(task)}
                    <StatefulButton
                      label="Retry"
                      variant="ghost"
                      size="sm"
                      action={() => retry(task)}
                      onError={(message) => setActionError(task.id, message && "Couldn't start this again. Try again.")}
                    />
                  {/if}
                </div>
              </div>

              {#if group === 'running'}
                <div class="live" out:collapse>
                  <div
                    class="bar"
                    role="progressbar"
                    aria-label="Progress"
                    aria-valuemin="0"
                    aria-valuemax="100"
                    aria-valuenow={Math.round(share(task) * 100)}
                    hidden={!hasBar(task)}
                  >
                    <div class="fill" style="transform: scaleX({share(task)})"></div>
                  </div>
                  <div class="status-line">
                    <p class="activity">
                      {#if task.status === 'Cancelling'}
                        Cancelling…
                      {:else if task.stats?.ai_curation}
                        Matching metadata with AI: <span class="num" use:roll={task.stats.ai_curation.processed}>{count(task.stats.ai_curation.processed)}</span> of {count(task.stats.ai_curation.total)} tracks
                      {:else if task.status === 'Pending'}
                        Waiting to start
                      {:else if task.total}
                        <span class="num" use:roll={task.progress}>{count(task.progress)}</span> of {count(task.total)} {unit(task)}
                      {:else}
                        Getting the track list…
                      {/if}
                    </p>
                    {@render detailsToggle(task.id, open)}
                  </div>
                </div>
              {:else}
                <div class="problem" transition:slide={{ duration: duration(200) }}>
                  {#if stopped}
                    <p class="problem-text warning-text">Stopped before finishing</p>
                  {:else}
                    <p class="problem-text error-text">{plain(task.error ?? '')}</p>
                  {/if}
                  <p class="problem-meta">{problemMeta(task, stopped)}</p>
                  {#if rerunHint(task)}<p class="problem-meta">{rerunHint(task)}</p>{/if}
                </div>
              {/if}

              {#if result(task).length > 0 || (group === 'attention' && hasMore(task))}
                <div class="figures">
                  {#each result(task) as part}<span class="part" class:error-text={part.tone === 'error'}>{part.text}</span>{/each}
                  {#if group === 'attention'}{@render detailsToggle(task.id, open)}{/if}
                </div>
              {/if}
            {/if}

            {#if actionErrors[task.id]}
              <p class="action-error" role="alert">{actionErrors[task.id]}</p>
            {/if}

            {#if open}
              <div class="details" id="details-{task.id}" transition:slide={{ duration: duration(200) }}>
                {#if task.stats && task.stats.errors.length > 0}
                  <h3 class="detail-title">Failed ({count(task.stats.errors.length)})</h3>
                  <ul class="detail-list">
                    {#each task.stats.errors as err}
                      <li class="detail-row">
                        {#if err.provider_url}
                          <a href={err.provider_url} target="_blank" rel="noopener noreferrer" class="detail-track detail-link">
                            <span class="detail-text">{trackName(err.track)}</span>
                            <i class="pxi pxi-external-link ext-icon" aria-hidden="true"></i>
                          </a>
                        {:else}
                          <span class="detail-track">{trackName(err.track)}</span>
                        {/if}
                        <span class="detail-reason error-text">{plain(err.reason)}</span>
                      </li>
                    {/each}
                  </ul>
                {/if}

                {#if task.stats && task.stats.to_validate > 0}
                  <h3 class="detail-title">To review ({count(task.stats.to_validate)})</h3>
                  {#if task.stats.to_validate_tracks && task.stats.to_validate_tracks.length > 0}
                    <ul class="detail-list">
                      {#each task.stats.to_validate_tracks as item}
                        <li class="detail-row">
                          <span class="detail-track">{trackName(item.track)}</span>
                          <span class="detail-reason">{reasonLabel(item.reason)}</span>
                        </li>
                      {/each}
                    </ul>
                  {/if}
                  <div class="detail-action">
                    <button class="btn-secondary btn-sm" onclick={() => onNavigateValidations?.()}>
                      Review these tracks<i class="pxi pxi-arrow-right" aria-hidden="true"></i>
                    </button>
                  </div>
                {/if}

                <p class="facts">
                  {#if task.created_at}Started {full(task.created_at)}.{/if}
                  {#if group === 'finished' && task.updated_at}
                    {task.status === 'Cancelled' ? 'Cancelled' : 'Finished'} {full(task.updated_at)}.
                  {/if}
                </p>

                {#if group === 'finished' && canRetry(task)}
                  <div class="detail-action">
                    <StatefulButton
                      label={task.status === 'Completed' ? 'Run again' : 'Retry'}
                      variant="ghost"
                      size="sm"
                      action={() => retry(task)}
                      onError={(message) => setActionError(task.id, message && "Couldn't start this again. Try again.")}
                    />
                  </div>
                {/if}

                <details class="technical">
                  <summary>Technical details</summary>
                  <pre>{technical(task)}</pre>
                </details>
              </div>
            {/if}
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .tasks-page {
    display: flex;
    flex-direction: column;
    gap: 24px;
    width: 100%;
    max-width: 960px;
    box-sizing: border-box;
    padding: var(--space-page);
  }

  .page-header {
    margin: 0;
  }
  h1 {
    margin: 0;
    font-size: 32px;
    line-height: 1.05;
  }

  /* ── The log: one list, hairlines between entries ────────────────────── */
  .log {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .entry {
    border-bottom: 1px solid var(--border-soft);
  }
  .entry.heading {
    border-bottom: 0;
    padding: 28px 0 8px;
  }
  .entry.heading:first-child {
    padding-top: 0;
  }
  h2 {
    margin: 0;
    font-size: 16px;
    font-weight: 600;
    line-height: 1.35;
    color: var(--text-bright);
  }
  .heading + .entry {
    border-top: 1px solid var(--border);
  }

  .title {
    min-width: 0;
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 14px;
    font-weight: 500;
    line-height: 1.4;
    color: var(--text-bright);
  }
  .platform {
    margin-left: 10px;
    font-size: 13px;
    font-weight: 400;
    color: var(--muted-2);
  }
  .error-text { color: var(--error); }
  .warning-text { color: var(--warning); }

  /* ── Running and needs attention: a roomy row ────────────────────────── */
  .entry.running,
  .entry.attention {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 16px 0;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }
  .head-text {
    min-width: 0;
  }
  .running .title,
  .attention .title {
    font-size: 16px;
    font-weight: 600;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }

  .live {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .bar {
    height: 6px;
    overflow: hidden;
    background: var(--surface-2);
  }
  .fill {
    width: 100%;
    height: 100%;
    background: var(--live);
    transform-origin: left;
    transition: transform var(--motion-normal) var(--ease-out);
  }
  .status-line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }
  .activity {
    margin: 0;
    font-size: 14px;
    font-variant-numeric: tabular-nums;
    color: var(--text);
  }

  .problem {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .problem-text {
    margin: 0;
    font-size: 14px;
    line-height: 1.45;
    overflow-wrap: anywhere;
  }
  .problem-meta {
    margin: 0;
    font-size: 13px;
    font-variant-numeric: tabular-nums;
    color: var(--muted-2);
  }

  .part + .part::before {
    content: '·';
    margin: 0 6px;
  }
  .figures {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px 0;
    font-size: 13px;
    font-variant-numeric: tabular-nums;
    color: var(--muted);
  }
  .link {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-height: 30px;
    margin: -4px -6px -4px auto;
    padding: 0 6px;
    border: 0;
    border-radius: var(--radius-chip);
    background: none;
    color: var(--muted);
    font-family: inherit;
    font-size: 13px;
    cursor: pointer;
  }
  .link:hover {
    background: var(--surface-2);
    color: var(--text-bright);
  }
  .link .pxi { font-size: 16px; }

  /* ── Finished: one quiet line, the whole line opens its details ──────── */
  .row-toggle {
    display: grid;
    grid-template-columns: minmax(0, 1.4fr) minmax(0, 1.6fr) 8.5rem 16px;
    align-items: center;
    gap: 16px;
    width: 100%;
    min-height: 44px;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font-family: inherit;
    text-align: left;
    cursor: pointer;
  }
  .row-toggle:hover .title { color: var(--accent); }
  .finished .title { font-weight: 400; color: var(--text); }
  .result {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 13px;
    font-variant-numeric: tabular-nums;
    color: var(--muted);
  }
  .when {
    font-size: 13px;
    font-variant-numeric: tabular-nums;
    text-align: right;
    color: var(--muted-2);
    white-space: nowrap;
  }
  .chevron {
    font-size: 16px;
    color: var(--muted-2);
  }

  /* ── Details on demand ───────────────────────────────────────────────── */
  .details {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 4px 0 16px;
  }
  .detail-title {
    margin: 8px 0 0;
    font-size: 13px;
    font-weight: 600;
    color: var(--text-bright);
  }
  .detail-list {
    display: flex;
    flex-direction: column;
    max-height: 320px;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
    border-top: 1px solid var(--border-soft);
  }
  .detail-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    min-height: 36px;
    padding: 6px 0;
    border-bottom: 1px solid var(--border-soft);
    font-size: 13px;
  }
  .detail-track {
    min-width: 0;
    overflow: hidden;
    color: var(--text);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .detail-link {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    text-decoration: none;
  }
  .detail-text {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .detail-link:hover { color: var(--accent); }
  .detail-link:hover .detail-text { text-decoration: underline; }
  .ext-icon {
    flex-shrink: 0;
    font-size: 16px;
    color: var(--muted-2);
  }
  .detail-reason {
    flex-shrink: 0;
    max-width: 55%;
    font-size: 12px;
    text-align: right;
    color: var(--muted);
    overflow-wrap: anywhere;
  }
  .detail-action {
    display: flex;
    justify-content: flex-start;
  }
  .technical {
    margin-top: 4px;
    font-size: 13px;
    color: var(--muted-2);
  }
  .technical summary {
    display: list-item;
    list-style-position: inside;
    padding: 6px 0;
    cursor: pointer;
  }
  .technical pre {
    max-height: 240px;
    margin: 4px 0 0;
    padding: 8px 12px;
    overflow: auto;
    border: 1px solid var(--border-soft);
    border-radius: var(--radius-control);
    font-family: var(--font-mono);
    font-size: 12px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    color: var(--muted);
  }
  .num { display: inline-block; font-variant-numeric: tabular-nums; }
  .facts {
    margin: 4px 0 0;
    font-size: 13px;
    color: var(--muted-2);
  }
  .action-error {
    margin: 0 0 12px;
    font-size: 13px;
    color: var(--error);
    overflow-wrap: anywhere;
  }
  .entry.running > .action-error,
  .entry.attention > .action-error { margin: 0; }

  /* ── Loading and load failure ────────────────────────────────────────── */
  .skeleton { padding: 15px 0; }
  .sk-line { width: 45%; height: 14px; }
  .callout .btn-sm { flex-shrink: 0; margin-left: auto; }

  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    h1 { font-size: 28px; }
    .row-toggle {
      grid-template-columns: minmax(0, 1fr) auto 16px;
      grid-template-areas:
        "title title chevron"
        "result when chevron";
      gap: 0 12px;
      padding: 8px 0;
    }
    .row-toggle .title { grid-area: title; }
    .row-toggle .result { grid-area: result; white-space: normal; }
    .row-toggle .when { grid-area: when; }
    .row-toggle .chevron { grid-area: chevron; }
    .head { flex-wrap: wrap; }
    .head-text { flex: 1 1 12rem; }
    .title { white-space: normal; overflow-wrap: anywhere; }
    .platform { display: block; margin-left: 0; }
    .detail-row { flex-wrap: wrap; gap: 2px 16px; }
    .detail-track { white-space: normal; overflow-wrap: anywhere; }
    .detail-reason { max-width: none; text-align: left; }
    .link { min-height: 44px; }
  }
</style>
