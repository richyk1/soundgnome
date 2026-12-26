<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { fly, slide } from 'svelte/transition';
  import {
    listIngestFiles,
    ingestFile,
    ingestAll,
    getTasks,
    type IngestFileEntry,
    type IngestFilesResponse,
    type IngestResult,
  } from '../lib/api';
  import type { TaskDto } from '../lib/types';
  import { uploadManager } from '../lib/uploadStore.svelte';
  import { collapse, duration, roll } from '../lib/motion';
  import { failure } from '../lib/reasons';
  import { flip } from 'svelte/animate';

  interface Props {
    /** When given, "needs review" results link to the review queue. */
    onNavigateValidations?: () => void;
  }
  let { onNavigateValidations }: Props = $props();

  // ── State ──────────────────────────────────────────────────────────────────

  let response: IngestFilesResponse | null = $state(null);
  let loadingFiles = $state(true);
  let filesError: string | null = $state(null);

  // Which file row is expanded (by absolute path)
  let expandedPath: string | null = $state(null);

  // Per-file ingest state
  let ingestingFile: string | null = $state(null);
  let fileResults: Record<string, { ok: boolean; message: string }> = $state({});

  // Batch ingest state
  let batchTaskId: number | null = $state(null);
  let batchTask: TaskDto | null = $state(null);
  let batchError: string | null = $state(null);
  let batchIngesting = $state(false);

  // Poll interval for task progress
  let pollInterval: ReturnType<typeof setInterval> | null = null;

  // Scheduled auto-ingest
  let pollHours = $state(0);
  let pollMinutes = $state(30);
  let pollEnabled = $state(false);
  let pollTimerId: ReturnType<typeof setInterval> | null = null;
  let pollMsg: string | null = $state(null);

  // ── Files ──────────────────────────────────────────────────────────────────

  async function loadFiles() {
    loadingFiles = true;
    filesError = null;
    try {
      response = await listIngestFiles();
    } catch (e: unknown) {
      filesError = failure('read the server folder', e, false);
    } finally {
      loadingFiles = false;
    }
  }

  onMount(loadFiles);

  function toggleExpand(path: string) {
    expandedPath = expandedPath === path ? null : path;
  }

  // ── Single-file ingest ─────────────────────────────────────────────────────

  async function handleIngestFile(e: Event, file: IngestFileEntry) {
    e.stopPropagation(); // don't toggle the expand panel
    if (ingestingFile) return;
    ingestingFile = file.path;
    const prev = { ...fileResults };
    delete prev[file.path];
    fileResults = prev;

    try {
      const result: IngestResult = await ingestFile(file.path);
      fileResults = {
        ...fileResults,
        [file.path]: {
          ok: true,
          message: result.needs_validation
            ? 'Needs review'
            : 'Added',
        },
      };
      // Let "Added" show before the row closes up.
      await new Promise((resolve) => setTimeout(resolve, 600));
      await loadFiles();
    } catch (err: unknown) {
      fileResults = {
        ...fileResults,
        [file.path]: {
          ok: false,
          message: failure('add this file', err, false),
        },
      };
    } finally {
      ingestingFile = null;
    }
  }

  // ── Batch ingest ───────────────────────────────────────────────────────────

  async function handleIngestAll() {
    if (batchIngesting) return;
    batchIngesting = true;
    batchError = null;
    batchTask = null;
    batchTaskId = null;
    stopTaskPoll();

    try {
      const res = await ingestAll();
      batchTaskId = res.task_id;
      startTaskPoll();
      await loadFiles();
    } catch (e: unknown) {
      batchError = failure('start adding files', e);
      batchIngesting = false;
    }
  }

  function startTaskPoll() {
    pollInterval = setInterval(async () => {
      if (batchTaskId === null) return;
      try {
        const tasks = await getTasks();
        const t = tasks.find((x) => x.id === batchTaskId) ?? null;
        batchTask = t;
        if (t && (t.status === 'Completed' || t.status === 'Failed' || t.status === 'Cancelled')) {
          stopTaskPoll();
          batchIngesting = false;
          await loadFiles();
        }
      } catch {
        // ignore transient poll errors
      }
    }, 1500);
  }

  function stopTaskPoll() {
    if (pollInterval !== null) {
      clearInterval(pollInterval);
      pollInterval = null;
    }
  }

  // ── Scheduled auto-ingest ──────────────────────────────────────────────────

  function applyPollSchedule() {
    stopSchedule();
    pollMsg = null;
    const ms = (pollHours * 3600 + pollMinutes * 60) * 1000;
    if (!pollEnabled || ms <= 0) return;
    pollTimerId = setInterval(async () => {
      try {
        const res = await ingestAll();
        pollMsg = `Started adding server files at ${new Date().toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' })}.`;
        batchTaskId = res.task_id;
        batchIngesting = true;
        startTaskPoll();
        await loadFiles();
      } catch (e: unknown) {
        pollMsg = failure('add the server files', e, false);
      }
    }, ms);
  }

  function stopSchedule() {
    if (pollTimerId !== null) {
      clearInterval(pollTimerId);
      pollTimerId = null;
    }
  }

  onDestroy(() => {
    stopTaskPoll();
    stopSchedule();
  });

  // ── Helpers ────────────────────────────────────────────────────────────────

  function formatBytes(n: number): string {
    if (n < 1024) return `${n} B`;
    if (n < 1024 ** 2) return `${(n / 1024).toFixed(1)} KB`;
    if (n < 1024 ** 3) return `${(n / 1024 ** 2).toFixed(1)} MB`;
    return `${(n / 1024 ** 3).toFixed(2)} GB`;
  }

  function formatSeconds(s: number): string {
    const m = Math.floor(s / 60);
    const sec = s % 60;
    return `${m}:${sec.toString().padStart(2, '0')}`;
  }

  function fraction(done: number, total: number | null | undefined): number {
    return total ? Math.min(1, done / total) : 0;
  }

  function plural(n: number, one: string, many = `${one}s`): string {
    return `${n} ${n === 1 ? one : many}`;
  }

  // Uploads land in `_uploads/<id>/...`; people only care about the folders they chose.
  function shownDir(relativePath: string): string {
    const dir = relativePath.slice(0, relativePath.lastIndexOf('/') + 1);
    return dir.replace(/^_uploads\/[0-9a-f-]{36}\//i, '');
  }

  function dateOnly(d: string): string {
    return d.split('T')[0];
  }

  const taskEnded = (t: TaskDto) => t.status === 'Completed' || t.status === 'Failed' || t.status === 'Cancelled';

  // ── Browser upload ──────────────────────────────────────────────────────────
  type DropEntry = { file: File; relativePath: string };

  const up = uploadManager;
  let fileInput: HTMLInputElement;
  let folderInput: HTMLInputElement;
  let dragOver = $state(false);
  // Animate rows in only while the list is short; hundreds of them at once would just stutter.
  let animateRows = $derived(up.total <= 60);
  let pickNote: string | null = $state(null);

  function summarizePick(r: { added: number; skippedNonAudio: number; skippedDuplicate: number }) {
    if (r.added === 0 && r.skippedNonAudio === 0 && r.skippedDuplicate === 0) {
      pickNote = null;
      return;
    }
    const parts: string[] = [];
    if (r.added > 0) parts.push(`Added ${plural(r.added, 'track')}.`);
    if (r.skippedNonAudio > 0)
      parts.push(`Skipped ${plural(r.skippedNonAudio, 'file')} that ${r.skippedNonAudio === 1 ? "isn't" : "aren't"} audio.`);
    if (r.skippedDuplicate > 0) parts.push(`${plural(r.skippedDuplicate, 'file')} already in the list.`);
    pickNote = parts.join(' ');
  }

  function pickedFiles(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const entries: DropEntry[] = Array.from(input.files ?? []).map((file) => ({
      file,
      relativePath: (file as File & { webkitRelativePath?: string }).webkitRelativePath || file.name,
    }));
    summarizePick(uploadManager.addFiles(entries));
    input.value = '';
  }

  async function droppedFiles(e: DragEvent) {
    e.preventDefault();
    dragOver = false;
    if (!e.dataTransfer) return;
    summarizePick(uploadManager.addFiles(await readDataTransfer(e.dataTransfer)));
  }

  async function readDataTransfer(dt: DataTransfer): Promise<DropEntry[]> {
    const roots = Array.from(dt.items)
      .filter((it) => it.kind === 'file')
      .map((it) => it.webkitGetAsEntry?.())
      .filter((entry): entry is FileSystemEntry => !!entry);
    if (roots.length === 0) {
      return Array.from(dt.files).map((file) => ({ file, relativePath: file.name }));
    }
    const out: DropEntry[] = [];
    await Promise.all(roots.map((entry) => walkEntry(entry, '', out)));
    return out;
  }

  // Recurse a dropped folder tree. readEntries returns in chunks, so keep reading
  // until it yields an empty batch.
  function walkEntry(entry: FileSystemEntry, prefix: string, out: DropEntry[]): Promise<void> {
    return new Promise((resolve) => {
      if (entry.isFile) {
        (entry as FileSystemFileEntry).file(
          (file) => {
            out.push({ file, relativePath: prefix + file.name });
            resolve();
          },
          () => resolve(),
        );
      } else if (entry.isDirectory) {
        const reader = (entry as FileSystemDirectoryEntry).createReader();
        const dirPrefix = `${prefix}${entry.name}/`;
        const readBatch = () => {
          reader.readEntries(
            (batch) => {
              if (batch.length === 0) {
                resolve();
                return;
              }
              Promise.all(batch.map((child) => walkEntry(child, dirPrefix, out))).then(readBatch);
            },
            () => resolve(),
          );
        };
        readBatch();
      } else {
        resolve();
      }
    });
  }
</script>

{#snippet bar(value: number)}
  <div class="bar"><i style:transform="scaleX({value})"></i></div>
{/snippet}

<!-- What happened to the tracks that were added: one line per outcome. -->
{#snippet outcome(task: TaskDto)}
  {@const st = task.stats}
  <ul class="outcome" transition:slide={{ duration: duration(200) }}>
    {#if st}
      <li><span use:roll={st.downloaded}>{plural(st.downloaded, 'track')}</span> added to your library</li>
      {#if st.skipped > 0}
        <li class="quiet">{plural(st.skipped, 'track')} {st.skipped === 1 ? 'was' : 'were'} already in your library</li>
      {/if}
      {#if st.to_validate > 0}
        <li class="warn">
          {plural(st.to_validate, 'track')} {st.to_validate === 1 ? 'needs' : 'need'} your review
          {#if onNavigateValidations}
            <button type="button" class="link" onclick={onNavigateValidations}>Review</button>
          {/if}
        </li>
      {/if}
      {#if st.errors.length > 0}
        <li class="err">
          {plural(st.errors.length, 'track')} couldn't be added
          <ul class="reasons">
            {#each st.errors.slice(0, 5) as e}
              <li><span class="reason-track">{e.track}</span> {e.reason}</li>
            {/each}
            {#if st.errors.length > 5}<li>and {st.errors.length - 5} more</li>{/if}
          </ul>
        </li>
      {/if}
    {/if}
    {#if task.status === 'Failed'}
      <li class="err">Adding stopped early.</li>
    {:else if task.status === 'Cancelled'}
      <li class="err">Adding was cancelled before it finished.</li>
    {/if}
  </ul>
{/snippet}

<div class="ingest-page">
  <h1>Add music</h1>

  <!-- ── From this device ─────────────────────────────────────────────────── -->
  <section class="upload" aria-label="Add from this device">
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div
      class="dropzone"
      class:drag={dragOver}
      onclick={() => fileInput.click()}
      ondragover={(e) => {
        e.preventDefault();
        dragOver = true;
      }}
      ondragleave={() => (dragOver = false)}
      ondrop={droppedFiles}
    >
      <p class="dz-title">
        {#if dragOver}Release to add them{:else}<span class="dz-drop">Drop tracks or folders here</span><span class="dz-touch">Add tracks or folders</span>{/if}
      </p>
      <p class="dz-hint">MP3, FLAC, M4A, OGG, WAV and more</p>
      <div class="dz-actions">
        <button class="btn-secondary" onclick={(e) => { e.stopPropagation(); fileInput.click(); }}>Choose files</button>
        <button class="btn-secondary" onclick={(e) => { e.stopPropagation(); folderInput.click(); }}>Choose folder</button>
      </div>
    </div>
    <input
      bind:this={fileInput}
      type="file"
      multiple
      accept="audio/*,.mp3,.flac,.m4a,.mp4,.aac,.ogg,.opus,.wav"
      class="hidden-input"
      onchange={pickedFiles}
    />
    <!-- svelte-ignore a11y_missing_attribute -->
    <input
      bind:this={folderInput}
      type="file"
      webkitdirectory
      multiple
      class="hidden-input"
      onchange={pickedFiles}
    />
    {#if pickNote}
      <p class="pick-note" role="status" transition:slide={{ duration: duration(160) }}>{pickNote}</p>
    {/if}

    {#if up.total > 0}
      <div class="queue" transition:slide={{ duration: duration(200) }}>
        <div class="q-head">
          <div class="q-status" role="status">
            {#if up.phase === 'uploading'}
              <p class="q-title">Uploading <span use:roll={up.uploadedCount}>{up.uploadedCount}</span> of {up.total}</p>
              <p class="q-sub">{formatBytes(up.uploadedBytes)} of {formatBytes(up.totalBytes)}</p>
            {:else if up.phase === 'ingesting'}
              <p class="q-title">Adding to your library</p>
              {#if up.ingestTask?.total}
                <p class="q-sub">{up.ingestTask.progress} of {up.ingestTask.total}</p>
              {/if}
            {:else if up.phase === 'done'}
              <p class="q-title">{plural(up.uploadedCount, 'track')} uploaded</p>
            {:else}
              <p class="q-title">{plural(up.total, 'track')}</p>
              <p class="q-sub">{formatBytes(up.totalBytes)}</p>
            {/if}
          </div>
          <div class="q-actions">
            {#if up.phase === 'idle'}
              <button class="quiet" onclick={() => up.reset()}>Clear</button>
              <button class="btn-primary" onclick={() => up.start()}>Upload</button>
            {:else if up.phase === 'uploading'}
              <button class="quiet" onclick={() => up.cancel()}>Cancel</button>
            {:else if up.phase === 'done'}
              <button class="btn-secondary" onclick={() => up.reset()}>Clear</button>
            {/if}
          </div>
        </div>

        {#if up.phase === 'uploading'}
          <div transition:slide={{ duration: duration(160) }}>{@render bar(up.totalBytes ? up.uploadedBytes / up.totalBytes : 0)}</div>
        {:else if up.phase === 'ingesting' && up.ingestTask?.total}
          <div transition:slide={{ duration: duration(160) }}>{@render bar(fraction(up.ingestTask.progress, up.ingestTask.total))}</div>
        {/if}

        {#if up.phase === 'done'}
          {#if up.ingestError}
            <p class="err-line" role="alert" transition:slide={{ duration: duration(160) }}>
              Uploaded, but adding them to your library didn't start.
            </p>
          {/if}
          {#if up.ingestTask && taskEnded(up.ingestTask)}
            {@render outcome(up.ingestTask)}
          {/if}
          {#if up.errorCount > 0}
            <p class="err-line" role="alert" transition:slide={{ duration: duration(160) }}>
              {plural(up.errorCount, 'file')} didn't upload.
              <button type="button" class="link" onclick={() => up.retryFailed()}>Try again</button>
            </p>
          {/if}
        {/if}

        <ul class="q-list">
          {#each up.items as it (it.id)}
            <li
              class="q-row"
              class:err={it.state === 'error'}
              transition:slide={{ duration: animateRows ? duration(180) : 0 }}
            >
              <span class="q-name" title={shownDir(it.relativePath) + it.file.name}>
                {#if shownDir(it.relativePath)}<span class="q-dir">{shownDir(it.relativePath)}</span>{/if}{it.file.name}
              </span>
              <span class="q-state">
                {#if it.state === 'uploading'}
                  <span class="mini"><i style:transform="scaleX({it.size ? it.loaded / it.size : 0})"></i></span>
                  <span class="q-pct">{it.size ? Math.round((it.loaded / it.size) * 100) : 0}%</span>
                {:else if it.state === 'uploaded'}
                  <i class="pxi pxi-check" aria-hidden="true"></i>Uploaded
                {:else if it.state === 'queued'}
                  {formatBytes(it.size)}
                {/if}
              </span>
              {#if it.state === 'error'}
                <span class="q-err">{failure('upload this file', it.error, false)}</span>
              {/if}
            </li>
          {/each}
        </ul>
      </div>
    {/if}
  </section>

  <!-- ── Already on the server ───────────────────────────────────────────── -->
  <section class="server" aria-label="Server folder">
    <div class="sec-head">
      <div class="sec-title">
        <h2>Server folder</h2>
        {#if response && !loadingFiles && !filesError}
          <span class="sec-count">{plural(response.files.length, 'file')}</span>
        {/if}
      </div>
      <div class="sec-actions">
        <button class="btn-secondary btn-sm" onclick={loadFiles} disabled={loadingFiles}>Refresh</button>
        <button
          class="btn-secondary"
          disabled={batchIngesting || loadingFiles || !response || response.files.length === 0}
          aria-busy={batchIngesting}
          onclick={handleIngestAll}
        >
          {#key batchIngesting}
            <span class="act-in" in:fly={{ y: 4, duration: duration(150) }}>
              {#if batchIngesting}<i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Adding{:else}Add all{/if}
            </span>
          {/key}
        </button>
      </div>
    </div>
    {#if response}
      <p class="dir-path">{response.ingest_dir}</p>
    {/if}

    <div class="auto">
      <label class="auto-check">
        <input type="checkbox" role="switch" class="switch" bind:checked={pollEnabled} onchange={applyPollSchedule} />
        <span>Add files from here automatically every</span>
      </label>
      <span class="interval" class:off={!pollEnabled}>
        <input
          type="number"
          min="0"
          max="23"
          bind:value={pollHours}
          disabled={!pollEnabled}
          onchange={applyPollSchedule}
          aria-label="Hours"
        /><span class="unit">h</span>
        <input
          type="number"
          min="0"
          max="59"
          step="5"
          bind:value={pollMinutes}
          disabled={!pollEnabled}
          onchange={applyPollSchedule}
          aria-label="Minutes"
        /><span class="unit">min</span>
      </span>
      {#if pollEnabled}
        <span class="auto-note" transition:slide={{ axis: 'x', duration: duration(160) }}>Only while this page is open.</span>
      {/if}
    </div>
    {#if pollMsg}<p class="auto-msg" role="status">{pollMsg}</p>{/if}

    {#if batchError}
      <p class="err-line" role="alert" transition:slide={{ duration: duration(160) }}>{batchError}</p>
    {/if}

    {#if batchIngesting || batchTask}
      <div class="batch" transition:slide={{ duration: duration(200) }}>
        {#if batchTask && taskEnded(batchTask)}
          {@render outcome(batchTask)}
        {:else}
          <p class="q-title">
            Adding to your library{#if batchTask?.total}: <span use:roll={batchTask.progress}>{batchTask.progress}</span> of {batchTask.total}{/if}
          </p>
          {#if batchTask?.total}{@render bar(fraction(batchTask.progress, batchTask.total))}{/if}
        {/if}
      </div>
    {/if}

    {#if filesError}
      <div class="callout callout-error" role="alert">
        <i class="pxi pxi-square-alert" aria-hidden="true"></i>
        <div class="callout-body"><strong>{filesError}</strong></div>
      </div>
    {:else if loadingFiles && !response}
      <ul class="file-list" aria-hidden="true">
        {#each { length: 3 } as _}
          <li class="file-row"><span class="sk sk-name"></span></li>
        {/each}
      </ul>
    {:else if !response || response.files.length === 0}
      <p class="folder-empty">No files in the server folder.</p>
    {:else}
      <ul class="file-list">
        {#each response.files as file (file.path)}
          {@const result = fileResults[file.path]}
          {@const expanded = expandedPath === file.path}

          <li
            class="file-row"
            class:expanded
            animate:flip={{ duration: duration(220) }}
            out:collapse={{ ms: 200 }}
          >
            <div class="file-header">
              <button
                type="button"
                class="file-expand"
                aria-expanded={expanded}
                onclick={() => toggleExpand(file.path)}
              >
                <i class="pxi {expanded ? 'pxi-chevron-down' : 'pxi-chevron-right'} chevron" aria-hidden="true"></i>
                <span class="file-text">
                  <span class="file-name">
                    {#if shownDir(file.relative_path)}
                      <span class="file-subdir">{shownDir(file.relative_path)}</span>
                    {/if}{file.name}
                  </span>
                  <span class="file-meta">
                    {#if file.tags?.title}
                      <span>{file.tags.artists.length > 0 ? `${file.tags.artists[0]} - ` : ''}{file.tags.title}</span>
                    {/if}
                    {#if file.tags?.duration_secs}<span>{formatSeconds(file.tags.duration_secs)}</span>{/if}
                    <span>{formatBytes(file.size_bytes)}</span>
                  </span>
                </span>
              </button>

              <div class="file-actions">
                {#if result?.ok}
                  <span class="added" class:review={result.message !== 'Added'}>
                    <i class="pxi pxi-check" aria-hidden="true"></i>{result.message}
                  </span>
                {:else}
                  <button
                    class="btn-secondary btn-sm"
                    disabled={!!ingestingFile}
                    aria-busy={ingestingFile === file.path}
                    onclick={(e) => handleIngestFile(e, file)}
                  >
                    {#key ingestingFile === file.path}
                      <span class="act-in" in:fly={{ y: 4, duration: duration(150) }}>
                        {#if ingestingFile === file.path}<i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Adding{:else}Add{/if}
                      </span>
                    {/key}
                  </button>
                {/if}
              </div>
            </div>

            {#if result && !result.ok}
              <p class="file-note" role="alert" transition:slide={{ duration: duration(160) }}>{result.message}</p>
            {/if}

            {#if expanded}
              <div class="file-detail" transition:slide={{ duration: duration(200) }}>
                {#if file.tags}
                  {@const t = file.tags}
                  <dl class="tags-grid">
                    {#if t.title}<dt>Title</dt><dd>{t.title}</dd>{/if}
                    {#if t.artists.length > 0}<dt>Artists</dt><dd>{t.artists.join(', ')}</dd>{/if}
                    {#if t.album}<dt>Album</dt><dd>{t.album}</dd>{/if}
                    {#if t.date}<dt>Released</dt><dd>{dateOnly(t.date)}</dd>{/if}
                    {#if t.genre}<dt>Genre</dt><dd>{t.genre}</dd>{/if}
                    {#if t.track_number}<dt>Track</dt><dd>{t.track_number}</dd>{/if}
                    {#if t.duration_secs}<dt>Length</dt><dd>{formatSeconds(t.duration_secs)}</dd>{/if}
                  </dl>
                {:else}
                  <p class="no-tags">No readable tags found in this file.</p>
                {/if}
                <p class="detail-path">{file.path}</p>
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </section>
</div>

<style>
  .ingest-page {
    display: flex;
    flex-direction: column;
    gap: 24px;
    width: 100%;
    box-sizing: border-box;
    padding: var(--space-page);
  }
  h1 {
    margin: 0;
    font-size: 28px;
    font-weight: 600;
    line-height: 1.1;
    letter-spacing: -0.035em;
  }
  @media (min-width: 768px) {
    h1 { font-size: 32px; }
  }
  h2 {
    margin: 0;
    font-size: 16px;
    font-weight: 600;
    line-height: 1.3;
  }
  .hidden-input { display: none; }

  .quiet {
    display: inline-flex;
    align-items: center;
    min-height: 32px;
    padding: 0 10px;
    border: 0;
    border-radius: var(--radius-chip);
    background: none;
    color: var(--muted);
    font: inherit;
    font-size: 13px;
    cursor: pointer;
  }
  .quiet:hover:not(:disabled) { color: var(--text-bright); background: var(--surface-2); }
  .quiet:disabled { opacity: 0.45; cursor: default; }
  .link {
    margin-left: 8px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--text-bright);
    font: inherit;
    text-decoration: underline;
    text-decoration-color: var(--border-heavy);
    text-underline-offset: 3px;
    cursor: pointer;
  }
  .act-in { display: inline-flex; align-items: center; gap: 8px; }

  /* ── Drop zone: the main thing on the page ───────────────────────────── */
  .upload { display: flex; flex-direction: column; gap: 16px; }
  .dropzone {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 56px 24px;
    border: 1px dashed var(--border-heavy);
    border-radius: var(--radius-card);
    cursor: pointer;
    transition:
      border-color var(--motion-fast) var(--ease-out),
      background-color var(--motion-fast) var(--ease-out);
  }
  .dropzone:hover { border-color: var(--muted-2); }
  .dropzone.drag {
    border-style: solid;
    border-color: var(--accent);
    background: var(--accent-muted);
  }
  /* Children must not steal dragover/dragleave from the zone. */
  .dropzone.drag > * { pointer-events: none; }
  .dz-title {
    margin: 0;
    font-size: 16px;
    font-weight: 600;
    color: var(--text-bright);
  }
  .dz-touch { display: none; }
  .dz-hint {
    margin: 0;
    font-size: 13px;
    color: var(--muted);
  }
  .dz-actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px;
    margin-top: 12px;
  }
  .pick-note {
    margin: 0;
    font-size: 13px;
    color: var(--muted);
  }

  /* ── Queue of picked files ───────────────────────────────────────────── */
  .queue { display: flex; flex-direction: column; gap: 12px; }
  .q-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }
  .q-status { display: flex; align-items: baseline; flex-wrap: wrap; gap: 0 12px; min-width: 0; }
  .q-title { margin: 0; font-size: 14px; font-weight: 600; color: var(--text-bright); font-variant-numeric: tabular-nums; }
  .q-sub { margin: 0; font-size: 13px; color: var(--muted); font-variant-numeric: tabular-nums; }
  .q-actions { display: flex; align-items: center; gap: 8px; flex-shrink: 0; }

  .bar {
    height: 4px;
    border-radius: 2px;
    background: var(--border);
    overflow: hidden;
  }
  .bar i {
    display: block;
    height: 100%;
    background: var(--live);
    transform-origin: left;
    transition: transform var(--motion-normal) var(--ease-out);
  }

  .outcome {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 14px;
    font-variant-numeric: tabular-nums;
    color: var(--text);
  }
  .outcome .quiet { margin: 0; padding: 0; min-height: 0; color: var(--muted); }
  li.quiet { color: var(--muted); }
  .outcome .warn { color: var(--warning); }
  .outcome .err { color: var(--error); }
  .reasons {
    list-style: none;
    margin: 4px 0 0;
    padding: 0;
    font-size: 13px;
    color: var(--muted);
  }
  .reason-track { color: var(--text); }
  .err-line {
    margin: 0;
    font-size: 14px;
    color: var(--error);
    overflow-wrap: anywhere;
  }
  .err-line .link { color: inherit; }

  .q-list {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 320px;
    overflow-y: auto;
    border-top: 1px solid var(--border-soft);
  }
  .q-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    column-gap: 16px;
    align-items: center;
    min-height: 40px;
    padding: 6px 0;
    border-bottom: 1px solid var(--border-soft);
    font-size: 13px;
  }
  .q-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text);
  }
  .q-dir { color: var(--muted-2); }
  .q-state {
    display: inline-flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    min-width: 120px;
    color: var(--muted-2);
    font-variant-numeric: tabular-nums;
  }
  .q-state .pxi { font-size: 16px; }
  .q-pct { min-width: 3ch; text-align: right; color: var(--muted); }
  .mini {
    width: 64px;
    height: 3px;
    border-radius: 2px;
    background: var(--border);
    overflow: hidden;
  }
  .mini i {
    display: block;
    height: 100%;
    background: var(--live);
    transform-origin: left;
    transition: transform var(--motion-normal) var(--ease-out);
  }
  .q-err {
    grid-column: 1 / -1;
    color: var(--error);
    overflow-wrap: anywhere;
  }

  /* ── Server folder: compact and secondary ────────────────────────────── */
  .server { display: flex; flex-direction: column; gap: 12px; margin-top: 16px; }
  .sec-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }
  .sec-title { display: flex; align-items: baseline; gap: 12px; }
  .sec-count { font-size: 13px; font-variant-numeric: tabular-nums; color: var(--muted-2); }
  .sec-actions { display: flex; align-items: center; gap: 8px; }
  .dir-path {
    margin: -6px 0 0;
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--muted-2);
    overflow-wrap: anywhere;
  }

  .auto {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px 10px;
    font-size: 14px;
  }
  .auto-check { display: inline-flex; align-items: center; gap: 10px; min-height: 44px; cursor: pointer; }
  .interval { display: inline-flex; align-items: center; gap: 4px; }
  .interval.off { opacity: 0.5; }
  .interval input {
    width: 60px;
    min-height: 32px;
    padding: 4px 8px;
    font-size: 14px;
    font-variant-numeric: tabular-nums;
  }
  .unit { margin-right: 6px; font-size: 13px; color: var(--muted); }
  .auto-note { font-size: 13px; color: var(--muted); white-space: nowrap; }
  .auto-msg { margin: 0; font-size: 13px; color: var(--muted); }

  .batch { display: flex; flex-direction: column; gap: 8px; }

  .folder-empty { margin: 0; padding: 8px 0; font-size: 14px; color: var(--muted); }

  .file-list { list-style: none; margin: 0; padding: 0; border-top: 1px solid var(--border-soft); }
  .file-row { border-bottom: 1px solid var(--border-soft); }
  .file-row:has(.sk) { padding: 14px 0; }
  .sk-name { display: block; width: 45%; height: 12px; }
  .file-header { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  .file-expand {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 52px;
    padding: 6px 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .chevron { flex-shrink: 0; font-size: 16px; color: var(--muted-2); }
  .file-text { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .file-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 14px;
    color: var(--text-bright);
  }
  .file-subdir { color: var(--muted-2); }
  .file-meta { display: flex; flex-wrap: wrap; font-size: 13px; color: var(--muted); font-variant-numeric: tabular-nums; }
  .file-meta > :global(span + span)::before { content: '·'; margin: 0 8px; color: var(--muted-2); }
  .file-actions { display: flex; align-items: center; gap: 12px; flex-shrink: 0; min-width: 0; }
  .file-note {
    margin: 0 0 12px 24px;
    font-size: 13px;
    line-height: 1.45;
    color: var(--error);
    overflow-wrap: anywhere;
  }
  .added.review { color: var(--warning); }
  .added { display: inline-flex; align-items: center; gap: 6px; min-width: 64px; justify-content: flex-end; font-size: 13px; color: var(--muted); }
  .added .pxi { font-size: 16px; }
  .file-actions .btn-secondary { min-width: 64px; overflow: hidden; }

  .file-detail { padding: 0 0 16px 24px; }
  .tags-grid {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: 4px 16px;
    margin: 0;
    font-size: 13px;
  }
  .tags-grid dt { color: var(--muted-2); }
  .tags-grid dd { margin: 0; color: var(--text); overflow-wrap: anywhere; }
  .no-tags { margin: 0; font-size: 13px; color: var(--muted); }
  .detail-path {
    margin: 10px 0 0;
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--muted-2);
    overflow-wrap: anywhere;
  }

  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .dropzone { padding: 36px 16px; }
    .dz-drop { display: none; }
    .dz-touch { display: inline; }
    .dz-actions { width: 100%; }
    .dz-actions :global(.btn-secondary) { flex: 1; min-height: 44px; }
    .quiet { min-height: 44px; }
    .q-head :global(.btn-primary), .q-head :global(.btn-secondary) { min-height: 44px; }
    .q-row { min-height: 44px; }
    .q-state { min-width: 0; }
    .sec-head { flex-wrap: wrap; }
    .sec-actions :global(.btn-secondary) { min-height: 44px; }
    .interval input { min-height: 44px; }
    .file-actions :global(.btn-sm) { min-height: 44px; }
    .file-expand { min-height: 44px; }
  }
</style>
