<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { flip } from 'svelte/animate';
  import { slide } from 'svelte/transition';
  import BackfillPanel from '../lib/BackfillPanel.svelte';
  import MissingFiles from '../lib/MissingFiles.svelte';
  import StatefulButton from '../lib/StatefulButton.svelte';
  import { collapse, duration, slideIndicator } from '../lib/motion';
  import { buildCron, HOUR_STEPS, parseCron, shiftSchedule, type Schedule } from '../lib/cron-schedule';
  import { formatFull, formatWhen, parseServerTime } from '../lib/server-time';
  import { getStorageStats, getSyncSchedules, createSyncSchedule, updateSyncSchedule, deleteSyncSchedule, triggerSyncSchedule,
    getSyncSettings, updateSyncSettings, triggerAllSyncSchedules,
    getYoutubeMusicStatus, connectYoutubeMusic, disconnectYoutubeMusic,
    getSoundcloudStatus, connectSoundcloud, disconnectSoundcloud,
    getSpotifyAudioStatus, connectSpotifyAudio, completeSpotifyAudio, disconnectSpotifyAudio, downloadUrl, embedArtwork, backfillFingerprints } from '../lib/api';
  import type { StorageStatsDto, SyncScheduleDto, SyncSettingsDto, SoundcloudStatusDto, SpotifyAudioStatusDto } from '../lib/api';
  import { getLastfmStatus, setLastfmCredentials, lastfmLogin, lastfmComplete, disconnectLastfm, type LastfmStatusDto } from '../lib/api';
  import { isScrobbleEnabled, setScrobbleEnabled, refreshStatus as refreshScrobbler } from '../lib/scrobbler';

  // ── Tab ────────────────────────────────────────────────────────────────────
  type Tab = 'sync' | 'storage' | 'providers' | 'artwork' | 'fingerprints' | 'missing';
  const TABS: { id: Tab; label: string }[] = [
    { id: 'sync', label: 'Sync' },
    { id: 'storage', label: 'Storage' },
    { id: 'providers', label: 'Providers' },
    { id: 'artwork', label: 'Artwork' },
    { id: 'fingerprints', label: 'Fingerprints' },
    { id: 'missing', label: 'Missing files' },
  ];

  let {
    initialTab = 'sync',
  }: {
    initialTab?: Tab;
  } = $props();

  let activeTab = $state<Tab>(untrack(() => initialTab));

  const message = (e: unknown) => (e instanceof Error ? e.message : String(e)).replace(/^custom error:\s*/i, '');

  // ── Storage ─────────────────────────────────────────────────────────────────
  let stats = $state<StorageStatsDto | null>(null);
  let storageLoading = $state(true);
  let storageError: string | null = $state(null);
  let shownArtists = $state(15);

  const ranked = $derived(stats ? [...stats.artists].sort((a, b) => b.bytes - a.bytes) : []);
  const biggest = $derived(ranked[0]?.bytes || 1);

  async function fetchStorage() {
    stats = await getStorageStats();
    storageError = null;
  }

  async function loadStorage() {
    try {
      await fetchStorage();
    } catch (err: unknown) {
      storageError = message(err);
    } finally {
      storageLoading = false;
    }
  }

  function formatBytes(bytes: number): string {
    const units = ['B', 'KB', 'MB', 'GB', 'TB'];
    let size = bytes;
    let unitIdx = 0;
    while (size >= 1024 && unitIdx < units.length - 1) {
      size /= 1024;
      unitIdx += 1;
    }
    if (unitIdx === 0) return `${bytes} ${units[0]}`;
    return `${size.toFixed(1)} ${units[unitIdx]}`;
  }

  // The bars grow from zero the first time they appear, never on refresh or
  // when coming back to the tab.
  let barsIntroPlayed = false;
  function grow(node: HTMLElement, scale: number) {
    if (barsIntroPlayed || duration(1) === 0) return;
    node.animate([{ transform: 'scaleX(0)' }, { transform: `scaleX(${scale})` }], {
      duration: 280,
      easing: 'cubic-bezier(.16, 1, .3, 1)',
    });
    setTimeout(() => (barsIntroPlayed = true));
  }

  // ── Sync: global schedule ────────────────────────────────────────────────────
  // The server runs the cron string in UTC. People pick a local time; the
  // string is converted at the edges and left exactly as stored until edited.
  type Mode = 'off' | 'daily' | 'hours' | 'weekly' | 'custom';
  const MODES: { id: Mode; label: string }[] = [
    { id: 'off', label: 'Off' },
    { id: 'daily', label: 'Every day' },
    { id: 'hours', label: 'Every few hours' },
    { id: 'weekly', label: 'Every week' },
    { id: 'custom', label: 'Custom' },
  ];
  const WEEKDAYS = [
    { day: 1, label: 'Monday' },
    { day: 2, label: 'Tuesday' },
    { day: 3, label: 'Wednesday' },
    { day: 4, label: 'Thursday' },
    { day: 5, label: 'Friday' },
    { day: 6, label: 'Saturday' },
    { day: 0, label: 'Sunday' },
  ];
  // Minutes to add to a UTC clock to get the local clock.
  const toLocal = -new Date().getTimezoneOffset();

  let settings: SyncSettingsDto | null = $state(null);
  let settingsLoading = $state(true);
  let settingsError: string | null = $state(null);
  let mode = $state<Mode>('daily');
  let cronDraft = $state('0 0 3 * * *');
  let timeDraft = $state('03:00');
  let everyDraft = $state(6);
  let dayDraft = $state(1);
  // An expression we could not read, kept so choosing Custom again brings it back.
  let unreadCron: string | null = null;
  let runAllNote: string | null = $state(null);

  const pad = (n: number) => String(n).padStart(2, '0');

  function applySettings(s: SyncSettingsDto) {
    settings = s;
    cronDraft = s.cron_expression;
    const utc = parseCron(s.cron_expression);
    unreadCron = utc ? null : s.cron_expression;
    const local: Schedule | null = utc ? shiftSchedule(utc, toLocal) : null;
    if (local?.kind === 'daily' || local?.kind === 'weekly') timeDraft = `${pad(local.hour)}:${pad(local.minute)}`;
    if (local?.kind === 'weekly') dayDraft = local.day;
    if (local?.kind === 'hours') everyDraft = local.every;
    mode = !s.enabled ? 'off' : local ? local.kind : 'custom';
  }

  /** Rewrites the cron string from the pickers; only ever called after an edit. */
  function rebuild() {
    const [hour, minute] = timeDraft.split(':').map(Number);
    let schedule: Schedule | null = null;
    if (mode === 'hours') {
      if (HOUR_STEPS.includes(everyDraft)) schedule = { kind: 'hours', every: everyDraft };
    } else if (Number.isInteger(hour) && Number.isInteger(minute)) {
      schedule = shiftSchedule(
        mode === 'weekly' ? { kind: 'weekly', day: dayDraft, hour, minute } : { kind: 'daily', hour, minute },
        -toLocal,
      );
    }
    if (schedule) cronDraft = buildCron(schedule);
  }

  function chooseMode(next: Mode) {
    mode = next;
    if (next === 'custom' && unreadCron !== null) cronDraft = unreadCron;
    else if (next === 'daily' || next === 'hours' || next === 'weekly') rebuild();
  }

  const scheduleValid = $derived(
    mode === 'custom'
      ? cronDraft.trim().length > 0
      : mode === 'hours'
        ? HOUR_STEPS.includes(everyDraft)
        : mode === 'off' || /^\d{2}:\d{2}$/.test(timeDraft),
  );

  async function loadSettings() {
    try {
      applySettings(await getSyncSettings());
    } catch (e: unknown) {
      settingsError = message(e);
    } finally {
      settingsLoading = false;
    }
  }

  async function saveSchedule() {
    const patch: { cron_expression?: string; enabled: boolean } = { enabled: mode !== 'off' };
    if (cronDraft !== settings?.cron_expression) patch.cron_expression = cronDraft.trim();
    applySettings(await updateSyncSettings(patch));
  }

  async function runAll() {
    runAllNote = null;
    const res = await triggerAllSyncSchedules();
    const n = res.task_ids.length;
    runAllNote = n === 0 ? 'Nothing is synced automatically yet.' : `Started ${n} ${n === 1 ? 'sync' : 'syncs'}.`;
    await loadSync();
    setTimeout(() => (runAllNote = null), 5000);
  }

  const when = (iso: string | null | undefined, empty: string) => {
    const date = parseServerTime(iso);
    return date ? formatWhen(date) : empty;
  };
  const whenFull = (iso: string | null | undefined) => {
    const date = parseServerTime(iso);
    return date ? formatFull(date) : undefined;
  };

  // ── Sync: subscriptions ──────────────────────────────────────────────────────
  let schedules: SyncScheduleDto[] = $state([]);
  let syncLoading = $state(true);
  let syncError: string | null = $state(null);

  // Create form
  let newUrl = $state('');
  let newLabel = $state('');
  let creating = $state(false);
  let createError: string | null = $state(null);

  async function loadSync() {
    try {
      schedules = await getSyncSchedules();
    } catch (e: unknown) {
      syncError = message(e);
    } finally {
      syncLoading = false;
    }
  }

  async function handleCreate(e: SubmitEvent) {
    e.preventDefault();
    if (!newUrl.trim()) return;
    creating = true;
    createError = null;
    try {
      await createSyncSchedule({
        url: newUrl.trim(),
        label: newLabel.trim() || null,
      });
      newUrl = '';
      newLabel = '';
      await loadSync();
    } catch (e: unknown) {
      createError = message(e);
    } finally {
      creating = false;
    }
  }

  async function toggleEnabled(schedule: SyncScheduleDto, input: HTMLInputElement) {
    syncError = null;
    try {
      const updated = await updateSyncSchedule(schedule.id, { enabled: input.checked });
      schedules = schedules.map((s) => (s.id === schedule.id ? updated : s));
    } catch (e: unknown) {
      input.checked = schedule.enabled;
      syncError = message(e);
    }
  }

  async function handleDelete(id: number) {
    if (!confirm('Stop syncing this automatically?')) return;
    syncError = null;
    try {
      await deleteSyncSchedule(id);
      schedules = schedules.filter((s) => s.id !== id);
    } catch (e: unknown) {
      syncError = message(e);
    }
  }

  async function syncNow(id: number) {
    await triggerSyncSchedule(id);
    await loadSync();
  }

  onMount(async () => {
    loadStorage();
    loadSettings();
    loadSync();
    loadSoundcloud();
    loadYoutubeMusic();
    loadSpotifyAudio();
    loadLastfm();
  });

  // ── SoundCloud ───────────────────────────────────────────────────────────────
  let scStatus: SoundcloudStatusDto | null = $state(null);
  let scLoading = $state(true);
  let scToken = $state('');
  let scPending = $state(false);
  let scError: string | null = $state(null);
  let scSuccess: string | null = $state(null);

  async function loadSoundcloud() {
    try {
      scStatus = await getSoundcloudStatus();
    } catch (e: unknown) {
      scError = message(e);
    } finally {
      scLoading = false;
    }
  }

  async function handleConnect(e: SubmitEvent) {
    e.preventDefault();
    const token = scToken.trim();
    if (!token || scPending) return;
    scPending = true;
    scError = null;
    scSuccess = null;
    try {
      scStatus = await connectSoundcloud(token);
      scToken = '';
    } catch (e: unknown) {
      scError = message(e);
    } finally {
      scPending = false;
    }
  }

  async function handleDisconnect() {
    scSuccess = null;
    scStatus = await disconnectSoundcloud();
    scToken = '';
  }

  // SoundCloud's own likes URL. The backend recognises it and routes it
  // through the normal playlist sync, so this reuses the download endpoint.
  const SOUNDCLOUD_LIKES_URL = 'https://soundcloud.com/you/likes';

  async function handleSyncLikes() {
    scSuccess = null;
    await downloadUrl(SOUNDCLOUD_LIKES_URL);
    scSuccess = 'Sync started. Follow it in Activity.';
  }

  // ── YouTube Music ───────────────────────────────────────────────────────────
  let ytConnected: boolean | null = $state(null);
  let ytCookies = $state('');
  let ytPending = $state(false);
  let ytError: string | null = $state(null);

  async function loadYoutubeMusic() {
    try {
      ytConnected = await getYoutubeMusicStatus();
    } catch (e: unknown) {
      ytError = message(e);
    }
  }

  async function handleYoutubeMusicConnect(e: SubmitEvent) {
    e.preventDefault();
    if (!ytCookies.trim() || ytPending) return;
    ytPending = true;
    ytError = null;
    try {
      ytConnected = await connectYoutubeMusic(ytCookies);
      ytCookies = '';
    } catch (e: unknown) {
      ytError = message(e);
    } finally {
      ytPending = false;
    }
  }

  async function handleYoutubeMusicDisconnect() {
    ytConnected = await disconnectYoutubeMusic();
  }

  // ── Spotify audio (librespot) ─────────────────────────────────────────────────
  let spaStatus: SpotifyAudioStatusDto | null = $state(null);
  let spaLoading = $state(true);
  let spaPending = $state(false);
  let spaError: string | null = $state(null);
  let spaSuccess: string | null = $state(null);
  let spaAuthorizing = $state(false);
  let spaRedirectUrl = $state('');

  async function loadSpotifyAudio() {
    try {
      spaStatus = await getSpotifyAudioStatus();
    } catch (e: unknown) {
      spaError = message(e);
    } finally {
      spaLoading = false;
    }
  }

  const SPOTIFY_LIKED_URL = 'https://open.spotify.com/collection/tracks';

  async function handleSpotifyAudioConnect() {
    spaSuccess = null;
    const authorizeUrl = await connectSpotifyAudio();
    window.open(authorizeUrl, '_blank', 'noopener');
    spaAuthorizing = true;
  }

  async function handleSpotifyAudioComplete() {
    if (spaPending || !spaRedirectUrl.trim()) return;
    spaPending = true;
    spaError = null;
    spaSuccess = null;
    try {
      spaStatus = await completeSpotifyAudio(spaRedirectUrl.trim());
      spaAuthorizing = false;
      spaRedirectUrl = '';
    } catch (e: unknown) {
      spaError = message(e);
    } finally {
      spaPending = false;
    }
  }

  async function handleSpotifyAudioSyncLikes() {
    spaSuccess = null;
    await downloadUrl(SPOTIFY_LIKED_URL);
    spaSuccess = 'Sync started. Follow it in Activity.';
  }

  async function handleSpotifyAudioDisconnect() {
    spaSuccess = null;
    spaStatus = await disconnectSpotifyAudio();
  }

  // ── Last.fm ───────────────────────────────────────────────────────────────────
  let lfmStatus: LastfmStatusDto | null = $state(null);
  let lfmLoading = $state(true);
  let lfmPending = $state(false);
  let lfmError: string | null = $state(null);
  let lfmSuccess: string | null = $state(null);
  let lfmKey = $state('');
  let lfmSecret = $state('');
  let lfmToken: string | null = $state(null);
  let lfmAuthUrl: string | null = $state(null);
  const LFM_PENDING = 'soundome:lastfm:pending';
  function savePending(url: string, token: string) {
    lfmAuthUrl = url;
    lfmToken = token;
    try {
      localStorage.setItem(LFM_PENDING, JSON.stringify({ url, token }));
    } catch {
      /* storage unavailable */
    }
  }
  function clearPending() {
    lfmAuthUrl = null;
    lfmToken = null;
    try {
      localStorage.removeItem(LFM_PENDING);
    } catch {
      /* storage unavailable */
    }
  }
  let scrobbleOn = $state(isScrobbleEnabled());

  async function loadLastfm() {
    try {
      lfmStatus = await getLastfmStatus();
      if (!lfmStatus.connected) {
        // Restore a pending authorization so a reload doesn't lose the finish step.
        try {
          const raw = localStorage.getItem(LFM_PENDING);
          if (raw) {
            const p = JSON.parse(raw);
            lfmAuthUrl = typeof p?.url === 'string' ? p.url : null;
            lfmToken = typeof p?.token === 'string' ? p.token : null;
          }
        } catch {
          /* ignore malformed pending */
        }
      }
    } catch (e: unknown) {
      lfmError = message(e);
    } finally {
      lfmLoading = false;
    }
  }

  async function handleLastfmCredentials(e: Event) {
    e.preventDefault();
    if (lfmPending || !lfmKey.trim() || !lfmSecret.trim()) return;
    lfmPending = true;
    lfmError = null;
    lfmSuccess = null;
    try {
      lfmStatus = await setLastfmCredentials(lfmKey.trim(), lfmSecret.trim());
      lfmSecret = '';
      lfmSuccess = 'Credentials saved. Now connect your account.';
    } catch (e: unknown) {
      lfmError = message(e);
    } finally {
      lfmPending = false;
    }
  }

  async function handleLastfmConnect() {
    lfmSuccess = null;
    const { url, token } = await lastfmLogin();
    savePending(url, token);
    window.open(url, '_blank', 'noopener');
  }

  async function handleLastfmComplete() {
    if (!lfmToken) return;
    lfmStatus = await lastfmComplete(lfmToken);
    clearPending();
    refreshScrobbler();
  }

  async function handleLastfmDisconnect() {
    lfmSuccess = null;
    lfmStatus = await disconnectLastfm();
    refreshScrobbler();
    clearPending();
  }

  function toggleScrobble() {
    scrobbleOn = !scrobbleOn;
    setScrobbleEnabled(scrobbleOn);
  }
</script>

<div class="tools-page">
  <header class="page-header">
    <h1>Tools</h1>
  </header>

  <div class="tabs" role="tablist" aria-label="Tools" use:slideIndicator>
    {#each TABS as tab (tab.id)}
      <button
        class="tab"
        class:active={activeTab === tab.id}
        role="tab"
        aria-selected={activeTab === tab.id}
        aria-controls="tools-panel"
        onclick={() => (activeTab = tab.id)}
      >{tab.label}</button>
    {/each}
  </div>

  <div id="tools-panel" role="tabpanel">
  <!-- ── Artwork tab ─────────────────────────────────────────────────────────── -->
  {#if activeTab === 'artwork'}
    <section class="tab-content">
      <BackfillPanel
        title="Embed artwork"
        description="Saves each track's cover art inside its file, so it also shows in other players and offline. Missing covers are looked up online."
        taskType="EmbedArtworkBackfill"
        activeLabel="Embedding artwork"
        okLabel="embedded"
        skipHint="Skipped tracks had no cover to find, or their file is missing."
        start={embedArtwork}
      />
    </section>
  {/if}

  <!-- ── Fingerprints tab ────────────────────────────────────────────────────── -->
  {#if activeTab === 'fingerprints'}
    <section class="tab-content">
      <BackfillPanel
        title="Fingerprint library"
        description="Identifies each track by how it sounds, so a track you already have is recognized when you upload it again, even if its tags differ."
        taskType="FingerprintBackfill"
        activeLabel="Fingerprinting tracks"
        okLabel="fingerprinted"
        skipHint="Skipped tracks were already fingerprinted, or their file is missing."
        start={backfillFingerprints}
      />
    </section>
  {/if}

  <!-- ── Missing files tab ───────────────────────────────────────────────────── -->
  {#if activeTab === 'missing'}
    <section class="tab-content">
      <MissingFiles />
    </section>
  {/if}

  <!-- ── Storage tab ─────────────────────────────────────────────────────────── -->
  {#if activeTab === 'storage'}
    <section class="tab-content narrow">
      {#if storageError}
        <div class="callout callout-error" role="alert">
          <i class="pxi pxi-square-alert" aria-hidden="true"></i>
          <div class="callout-body"><strong>Couldn't load storage.</strong></div>
        </div>
      {/if}

      {#if storageLoading}
        <ul class="usage-list" aria-hidden="true">
          {#each { length: 6 } as _}
            <li class="usage-row skeleton">
              <span class="sk sk-name"></span>
              <span class="sk sk-meta"></span>
            </li>
          {/each}
        </ul>
      {:else if stats}
        <div class="section-head">
          <div class="total">
            <p class="total-figure">{stats.total_formatted}</p>
            <p class="total-note">used by your library</p>
          </div>
          <StatefulButton
            label="Refresh"
            variant="ghost"
            size="sm"
            action={fetchStorage}
            onError={(m) => (storageError = m)}
          />
        </div>

        {#if ranked.length === 0}
          <div class="empty">
            <i class="pxi pxi-database" aria-hidden="true"></i>
            <p class="empty-title">Nothing stored yet</p>
            <p class="empty-hint">Download some tracks and their size will show up here.</p>
          </div>
        {:else}
          <h2>Biggest artists</h2>
          <ul class="usage-list">
            {#each ranked.slice(0, shownArtists) as artist (artist.id)}
              <li class="usage-row">
                <span class="usage-name">{artist.name}</span>
                <span class="usage-size">{formatBytes(artist.bytes)}<span class="usage-share">{artist.percent.toFixed(1)}%</span></span>
                <div class="usage-bar" aria-hidden="true">
                  <div
                    class="usage-fill"
                    style="transform: scaleX({Math.max(artist.bytes / biggest, 0.01)})"
                    use:grow={Math.max(artist.bytes / biggest, 0.01)}
                  ></div>
                </div>
              </li>
            {/each}
          </ul>
          {#if ranked.length > shownArtists}
            <div>
              <button class="btn-ghost btn-sm" onclick={() => (shownArtists += 30)}>Show more</button>
            </div>
          {/if}
        {/if}
      {/if}
    </section>
  {/if}

  <!-- ── Sync tab ────────────────────────────────────────────────────────────── -->
  {#if activeTab === 'sync'}
    <section class="tab-content narrow">
      <div class="section-head">
        <h2>Automatic sync</h2>
        {#if settings}
          <div class="section-actions">
            {#if runAllNote}<span class="note" role="status">{runAllNote}</span>{/if}
            <StatefulButton
              label="Sync all now"
              variant="ghost"
              size="sm"
              action={runAll}
              onError={(m) => (settingsError = m)}
            />
          </div>
        {/if}
      </div>

      {#if settingsError}
        <div class="callout callout-error" role="alert">
          <i class="pxi pxi-square-alert" aria-hidden="true"></i>
          <div class="callout-body"><span>{settingsError}</span></div>
        </div>
      {/if}

      {#if settingsLoading}
        <div class="rows" aria-hidden="true">
          {#each { length: 3 } as _}
            <div class="row"><span class="sk sk-label"></span><span class="sk sk-control"></span></div>
          {/each}
        </div>
      {:else if settings}
        <form class="schedule" onsubmit={(e) => e.preventDefault()}>
          <div class="rows">
            <div class="row">
              <label class="row-label" for="schedule-mode">Schedule</label>
              <div class="control">
                <select
                  id="schedule-mode"
                  class="select"
                  value={mode}
                  onchange={(e) => chooseMode(e.currentTarget.value as Mode)}
                >
                  {#each MODES as m (m.id)}<option value={m.id}>{m.label}</option>{/each}
                </select>
              </div>
            </div>

            {#if mode === 'weekly'}
              <div class="row" transition:slide={{ duration: duration(180) }}>
                <label class="row-label" for="schedule-day">On</label>
                <div class="control">
                  <select id="schedule-day" class="select" bind:value={dayDraft} onchange={rebuild}>
                    {#each WEEKDAYS as d (d.day)}<option value={d.day}>{d.label}</option>{/each}
                  </select>
                </div>
              </div>
            {/if}
            {#if mode === 'daily' || mode === 'weekly'}
              <div class="row" transition:slide={{ duration: duration(180) }}>
                <label class="row-label" for="schedule-time">At</label>
                <div class="control">
                  <input id="schedule-time" class="time" type="time" bind:value={timeDraft} oninput={rebuild} required />
                </div>
              </div>
            {/if}
            {#if mode === 'hours'}
              <div class="row" transition:slide={{ duration: duration(180) }}>
                <label class="row-label" for="schedule-every">Every</label>
                <div class="control">
                  <select id="schedule-every" class="select" bind:value={everyDraft} onchange={rebuild}>
                    {#each HOUR_STEPS as n (n)}<option value={n}>{n === 1 ? '1 hour' : `${n} hours`}</option>{/each}
                  </select>
                </div>
              </div>
            {/if}
            {#if mode === 'custom'}
              <div class="row" transition:slide={{ duration: duration(180) }}>
                <label class="row-label" for="schedule-cron">Cron expression</label>
                <div class="control stack">
                  <input id="schedule-cron" class="mono" type="text" bind:value={cronDraft} spellcheck="false" autocomplete="off" required />
                  <p class="hint">Seconds, minutes, hours, day, month, weekday. Runs in UTC.</p>
                </div>
              </div>
            {/if}

            <div class="row">
              <span class="row-label">Last run</span>
              <span class="value" title={whenFull(settings.last_run)}>{when(settings.last_run, 'Never')}</span>
            </div>
            <div class="row">
              <span class="row-label">Next run</span>
              <span class="value" title={settings.enabled ? whenFull(settings.next_run) : undefined}>{settings.enabled ? when(settings.next_run, 'Not scheduled') : 'Not scheduled'}</span>
            </div>
          </div>
          <div class="form-actions">
            <StatefulButton
              label="Save"
              variant="primary"
              action={saveSchedule}
              disabled={!scheduleValid}
              onError={(m) => (settingsError = m)}
              onSuccess={() => (settingsError = null)}
            />
          </div>
        </form>
      {/if}

      <div class="section-head spaced">
        <h2>Synced automatically{#if !syncLoading && schedules.length > 0}<span class="h-count">{schedules.length}</span>{/if}</h2>
      </div>

      <form class="add-link" onsubmit={handleCreate}>
        <input
          class="add-url"
          type="url"
          aria-label="Artist or playlist link"
          placeholder="Artist or playlist link"
          bind:value={newUrl}
          disabled={creating}
          required
        />
        <input
          class="add-label"
          type="text"
          aria-label="Name (optional)"
          placeholder="Name (optional)"
          bind:value={newLabel}
          disabled={creating}
        />
        <button type="submit" class="btn-secondary" disabled={creating || !newUrl.trim()}>
          {#if creating}<i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Adding{:else}Add{/if}
        </button>
      </form>
      {#if createError}
        <p class="field-error">{createError}</p>
      {/if}

      {#if syncError}
        <div class="callout callout-error" role="alert">
          <i class="pxi pxi-square-alert" aria-hidden="true"></i>
          <div class="callout-body"><span>{syncError}</span></div>
        </div>
      {/if}

      {#if syncLoading}
        <ul class="subs" aria-hidden="true">
          {#each { length: 3 } as _}
            <li class="sub skeleton">
              <span class="sk sk-name"></span>
              <span class="sk sk-sub"></span>
            </li>
          {/each}
        </ul>
      {:else if schedules.length === 0}
        <p class="empty-line">Nothing is synced automatically yet. Use Automatic sync on an artist or playlist page, or add a link above.</p>
      {:else}
        <ul class="subs">
          {#each schedules as schedule (schedule.id)}
            <li class="sub" class:paused={!schedule.enabled} animate:flip={{ duration: duration(220) }} out:collapse>
              <div class="sub-main">
                <p class="sub-title">{schedule.label ?? schedule.url ?? schedule.playlist_url}</p>
                <p class="sub-meta">
                  <span class="part">{schedule.entity_type === 'artist' ? 'Artist' : 'Playlist'}</span>{#if !schedule.enabled}<span class="part paused-note">Paused</span>{/if}<span class="part" title={whenFull(schedule.last_run)}>{schedule.last_run ? `Last synced ${when(schedule.last_run, '')}` : 'Never synced'}</span>
                </p>
                {#if schedule.label}
                  <p class="sub-url mono">{schedule.url ?? schedule.playlist_url}</p>
                {/if}
              </div>
              <div class="sub-actions">
                <label class="switch-target">
                  <input
                    type="checkbox"
                    role="switch"
                    class="switch"
                    checked={schedule.enabled}
                    aria-label="Sync {schedule.label ?? schedule.url ?? 'this one'} automatically"
                    onchange={(e) => toggleEnabled(schedule, e.currentTarget)}
                  />
                </label>
                <StatefulButton
                  label="Sync now"
                  variant="ghost"
                  size="sm"
                  action={() => syncNow(schedule.id)}
                  onError={(m) => (syncError = m)}
                />
                <button
                  class="btn-ghost btn-sm icon-only"
                  aria-label="Remove {schedule.label ?? schedule.url ?? 'subscription'}"
                  onclick={() => handleDelete(schedule.id)}
                ><i class="pxi pxi-trash" aria-hidden="true"></i></button>
              </div>
            </li>
          {/each}
        </ul>
      {/if}
    </section>
  {/if}

  <!-- ── Providers tab ───────────────────────────────────────────────────────── -->
  {#if activeTab === 'providers'}
    <section class="tab-content narrow providers">
      <!-- SoundCloud -->
      <div class="provider">
        <div class="provider-head">
          <div class="provider-id">
            <h2>SoundCloud</h2>
            {#if scLoading}
              <p class="state">Checking…</p>
            {:else if scStatus?.connected}
              <p class="state">Connected as <strong>{scStatus.username ?? 'unknown account'}</strong></p>
            {:else}
              <p class="state attention">Not connected</p>
            {/if}
          </div>
          {#if scStatus?.connected}
            <div class="provider-actions">
              <StatefulButton label="Sync my likes" variant="ghost" action={handleSyncLikes} onError={(m) => (scError = m)} />
              <StatefulButton label="Disconnect" variant="ghost" action={handleDisconnect} onError={(m) => (scError = m)} />
            </div>
          {/if}
        </div>

        {#if scError}
          <div class="callout callout-error" role="alert">
            <i class="pxi pxi-square-alert" aria-hidden="true"></i>
            <div class="callout-body"><span>{scError}</span></div>
          </div>
        {/if}
        {#if scSuccess}
          <p class="note" role="status">{scSuccess}</p>
        {/if}

        {#if !scLoading && !scStatus?.connected}
          <p class="provider-note">
            Downloads the original files uploaders allow, often FLAC, and age or region restricted tracks.
          </p>
          <form class="rows" onsubmit={handleConnect}>
            <div class="row">
              <label class="row-label" for="sc-token">Token</label>
              <div class="control stack">
                <input
                  id="sc-token"
                  type="password"
                  bind:value={scToken}
                  disabled={scPending}
                  autocomplete="off"
                  spellcheck="false"
                />
                <p class="hint">
                  Copy the oauth_token cookie: log in to soundcloud.com, open your browser's developer
                  tools, then Application (or Storage), Cookies.
                </p>
              </div>
            </div>
            <div class="form-actions">
              <button type="submit" class="btn-primary" disabled={scPending || !scToken.trim()}>
                {#if scPending}<i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Connecting{:else}Connect{/if}
              </button>
            </div>
          </form>
        {/if}
      </div>

      <!-- YouTube Music -->
      <div class="provider">
        <div class="provider-head">
          <div class="provider-id">
            <h2>YouTube Music</h2>
            {#if ytConnected}
              <p class="state">Connected</p>
            {:else if ytConnected === false}
              <p class="state attention">Not connected</p>
            {:else if !ytError}
              <p class="state">Checking…</p>
            {/if}
          </div>
          {#if ytConnected}
            <div class="provider-actions">
              <StatefulButton label="Disconnect" variant="ghost" action={handleYoutubeMusicDisconnect} onError={(m) => (ytError = m)} />
            </div>
          {/if}
        </div>

        {#if ytError}
          <div class="callout callout-error" role="alert">
            <i class="pxi pxi-square-alert" aria-hidden="true"></i>
            <div class="callout-body"><span>{ytError}</span></div>
          </div>
        {/if}

        {#if ytConnected === false}
          <p class="provider-note">
            Lists your playlists and Liked Music under Playlists, private ones too. Downloads don't need it.
          </p>
          <form class="rows" onsubmit={handleYoutubeMusicConnect}>
            <div class="row">
              <label class="row-label" for="yt-cookies">Login</label>
              <div class="control stack">
                <textarea
                  id="yt-cookies"
                  class="secret"
                  rows="3"
                  bind:value={ytCookies}
                  disabled={ytPending}
                  autocomplete="off"
                  spellcheck="false"
                ></textarea>
                <ol class="hint steps">
                  <li>On a computer, open a private browser window and sign in at music.youtube.com.</li>
                  <li>Open the developer tools (F12), choose Network, then reload the page.</li>
                  <li>Right-click the first line, music.youtube.com, and choose Copy, Copy as cURL.</li>
                  <li>Paste it here, then close the private window without signing out.</li>
                </ol>
                <p class="hint">
                  This gives access to your Google account. It is stored on this server only and used
                  only to read playlists.
                </p>
              </div>
            </div>
            <div class="form-actions">
              <button type="submit" class="btn-primary" disabled={ytPending || !ytCookies.trim()}>
                {#if ytPending}<i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Connecting{:else}Connect{/if}
              </button>
            </div>
          </form>
        {/if}
      </div>

      <!-- Spotify -->
      <div class="provider">
        <div class="provider-head">
          <div class="provider-id">
            <h2>Spotify</h2>
            {#if spaLoading}
              <p class="state">Checking…</p>
            {:else if spaStatus?.connected}
              <p class="state">Connected as <strong>{spaStatus.username ?? 'your Spotify account'}</strong></p>
            {:else}
              <p class="state attention">Not connected</p>
            {/if}
          </div>
          {#if spaStatus?.connected}
            <div class="provider-actions">
              <StatefulButton label="Sync my Liked Songs" variant="ghost" action={handleSpotifyAudioSyncLikes} onError={(m) => (spaError = m)} />
              <StatefulButton label="Disconnect" variant="ghost" action={handleSpotifyAudioDisconnect} onError={(m) => (spaError = m)} />
            </div>
          {/if}
        </div>

        {#if spaError}
          <div class="callout callout-error" role="alert">
            <i class="pxi pxi-square-alert" aria-hidden="true"></i>
            <div class="callout-body"><span>{spaError}</span></div>
          </div>
        {/if}
        {#if spaSuccess}
          <p class="note" role="status">{spaSuccess}</p>
        {/if}

        {#if !spaLoading && !spaStatus?.connected}
          <p class="provider-note">
            Needs Spotify Premium. Lets you download your Liked Songs and read track details from Spotify.
            Connecting opens a browser on the server, so it only works on a localhost install.
          </p>
          {#if spaAuthorizing}
            <form class="rows" onsubmit={(e) => { e.preventDefault(); handleSpotifyAudioComplete(); }}>
              <div class="row">
                <label class="row-label" for="spa-url">Redirect link</label>
                <div class="control stack">
                  <input
                    id="spa-url"
                    class="mono"
                    type="text"
                    placeholder="http://127.0.0.1:8898/login?code=..."
                    bind:value={spaRedirectUrl}
                    disabled={spaPending}
                    spellcheck="false"
                  />
                  <p class="hint">Approve in the Spotify tab, then paste the address it ends up on.</p>
                </div>
              </div>
              <div class="form-actions">
                <button type="submit" class="btn-primary" disabled={spaPending || !spaRedirectUrl.trim()}>
                  {#if spaPending}<i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Connecting{:else}Finish connecting{/if}
                </button>
              </div>
            </form>
          {:else}
            <div class="provider-actions">
              <StatefulButton label="Connect Spotify" variant="primary" action={handleSpotifyAudioConnect} onError={(m) => (spaError = m)} />
            </div>
          {/if}
        {/if}
      </div>

      <!-- Last.fm -->
      <div class="provider">
        <div class="provider-head">
          <div class="provider-id">
            <h2>Last.fm</h2>
            {#if lfmLoading}
              <p class="state">Checking…</p>
            {:else if lfmStatus?.connected}
              <p class="state">Connected as <strong>{lfmStatus.username ?? 'your account'}</strong></p>
            {:else}
              <p class="state attention">Not connected</p>
            {/if}
          </div>
          {#if lfmStatus?.connected}
            <div class="provider-actions">
              <StatefulButton label="Disconnect" variant="ghost" action={handleLastfmDisconnect} onError={(m) => (lfmError = m)} />
            </div>
          {/if}
        </div>

        {#if lfmError}
          <div class="callout callout-error" role="alert">
            <i class="pxi pxi-square-alert" aria-hidden="true"></i>
            <div class="callout-body"><span>{lfmError}</span></div>
          </div>
        {/if}
        {#if lfmSuccess}
          <p class="note" role="status">{lfmSuccess}</p>
        {/if}

        {#if lfmStatus?.connected}
          <div class="rows">
            <label class="row switch-row">
              <span class="row-label">Scrobble what I play</span>
              <input type="checkbox" role="switch" class="switch" checked={scrobbleOn} onchange={toggleScrobble} />
            </label>
          </div>
        {:else if !lfmLoading}
          <p class="provider-note">
            Sends what you play to your Last.fm profile. A play counts after half the track, or 4 minutes.
          </p>
          {#if lfmStatus?.configured}
            {#if lfmToken}
              <p class="provider-note">
                A Last.fm tab should have opened. If it didn't,
                {#if lfmAuthUrl}<a href={lfmAuthUrl} target="_blank" rel="noopener noreferrer">open the authorization page</a>{:else}connect again{/if}.
                Click Allow access there, then finish here.
              </p>
              <div class="provider-actions">
                <StatefulButton label="I've approved, finish" variant="primary" action={handleLastfmComplete} onError={(m) => (lfmError = m)} />
                <button class="btn-ghost" onclick={clearPending}>Cancel</button>
              </div>
            {:else}
              <div class="provider-actions">
                <StatefulButton label="Connect Last.fm" variant="primary" action={handleLastfmConnect} onError={(m) => (lfmError = m)} />
              </div>
            {/if}
          {:else}
            <form class="rows" onsubmit={handleLastfmCredentials}>
              <div class="row">
                <label class="row-label" for="lfm-key">API key</label>
                <div class="control">
                  <input id="lfm-key" type="text" bind:value={lfmKey} disabled={lfmPending} autocomplete="off" spellcheck="false" />
                </div>
              </div>
              <div class="row">
                <label class="row-label" for="lfm-secret">Shared secret</label>
                <div class="control stack">
                  <input id="lfm-secret" type="password" bind:value={lfmSecret} disabled={lfmPending} autocomplete="off" spellcheck="false" />
                  <p class="hint">
                    Get both from a free API account at
                    <a href="https://www.last.fm/api/account/create" target="_blank" rel="noopener noreferrer">last.fm/api/account/create</a>.
                  </p>
                </div>
              </div>
              <div class="form-actions">
                <button type="submit" class="btn-primary" disabled={lfmPending || !lfmKey.trim() || !lfmSecret.trim()}>
                  {#if lfmPending}<i class="pxi pxi-loader pxi-spin" aria-hidden="true"></i>Saving{:else}Save{/if}
                </button>
              </div>
            </form>
          {/if}
        {/if}
      </div>
    </section>
  {/if}
  </div>
</div>


<style>
  .tools-page {
    width: 100%;
    box-sizing: border-box;
    padding: var(--space-page);
    display: flex;
    flex-direction: column;
    gap: 24px;
  }

  .page-header {
    margin: 0;
  }
  .page-header h1 {
    font-size: 32px;
    line-height: 1.05;
  }

  .tabs { margin-bottom: 0; }

  .tab-content {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
  }
  .tab-content.narrow { max-width: 760px; }

  /* ── Section heads ───────────────────────────────────────────────────── */
  .section-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
  }
  .section-head.spaced { margin-top: 16px; }
  .section-actions {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  h2 {
    display: flex;
    align-items: baseline;
    gap: 8px;
    margin: 0;
    font-size: 16px;
    font-weight: 600;
    line-height: 1.35;
  }
  .h-count {
    font-size: 14px;
    font-weight: 400;
    font-variant-numeric: tabular-nums;
    color: var(--muted-2);
  }
  .note {
    margin: 0;
    font-size: 13px;
    color: var(--muted);
  }
  .hint {
    margin: 0;
    font-size: 13px;
    line-height: 1.45;
    color: var(--muted-2);
  }
  .hint a,
  .provider-note a { color: var(--accent); }
  .field-error {
    margin: 0;
    font-size: 13px;
    color: var(--error);
    overflow-wrap: anywhere;
  }
  .empty-line {
    margin: 0;
    padding: 16px 0;
    font-size: 14px;
    color: var(--muted);
  }

  /* ── Label + control rows ────────────────────────────────────────────── */
  .rows {
    display: flex;
    flex-direction: column;
    border-top: 1px solid var(--border);
  }
  .row {
    display: grid;
    grid-template-columns: 12rem minmax(0, 1fr);
    align-items: center;
    gap: 4px 24px;
    min-height: 56px;
    padding: 8px 0;
    border-bottom: 1px solid var(--border-soft);
  }
  .row-label {
    font-size: 14px;
    color: var(--text);
  }
  .value {
    font-size: 14px;
    font-variant-numeric: tabular-nums;
    color: var(--text);
  }
  .control {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .control.stack {
    flex-direction: column;
    align-items: stretch;
    gap: 6px;
  }
  .control.stack input { max-width: 28rem; }
  .control input[type='text'],
  .control input[type='password'],
  .control input[type='time'],
  .select,
  .add-link input {
    padding: 8px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-control);
    background: var(--surface);
    color: var(--text);
    font-family: inherit;
    font-size: 14px;
  }
  .select {
    width: auto;
    min-width: 12rem;
    max-width: 100%;
  }
  .control input[type='time'] { width: 9rem; }
  .form-actions {
    display: flex;
    justify-content: flex-start;
    padding-top: 12px;
  }
  .schedule { display: flex; flex-direction: column; }

  /* ── Storage ─────────────────────────────────────────────────────────── */
  .total {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .total-figure {
    margin: 0;
    font-size: 28px;
    font-weight: 600;
    line-height: 1.15;
    font-variant-numeric: tabular-nums;
    color: var(--text-bright);
  }
  .total-note {
    margin: 0;
    font-size: 13px;
    color: var(--muted-2);
  }
  .usage-list {
    list-style: none;
    margin: 0;
    padding: 0;
    border-top: 1px solid var(--border);
  }
  .usage-row {
    display: grid;
    grid-template-columns: minmax(8rem, 1fr) minmax(6rem, 1.4fr) 9.5rem;
    grid-template-areas: "name bar size";
    align-items: center;
    gap: 16px;
    min-height: 44px;
    padding: 8px 0;
    border-bottom: 1px solid var(--border-soft);
  }
  .usage-name {
    grid-area: name;
    min-width: 0;
    overflow: hidden;
    font-size: 14px;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text);
  }
  .usage-bar {
    grid-area: bar;
    height: 4px;
    overflow: hidden;
    background: var(--surface-2);
  }
  .usage-fill {
    width: 100%;
    height: 100%;
    background: var(--muted-2);
    transform-origin: left;
    transition: transform var(--motion-normal) var(--ease-out);
  }
  .usage-size {
    grid-area: size;
    display: flex;
    align-items: baseline;
    justify-content: flex-end;
    gap: 12px;
    font-size: 14px;
    font-variant-numeric: tabular-nums;
    color: var(--text);
  }
  .usage-share {
    min-width: 3rem;
    font-size: 13px;
    text-align: right;
    color: var(--muted-2);
  }

  /* ── Subscriptions ───────────────────────────────────────────────────── */
  .add-link {
    display: grid;
    grid-template-columns: minmax(0, 2fr) minmax(0, 1fr) auto;
    gap: 8px;
  }
  .subs {
    list-style: none;
    margin: 0;
    padding: 0;
    border-top: 1px solid var(--border);
  }
  .sub {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 12px 0;
    border-bottom: 1px solid var(--border-soft);
  }
  .sub-main {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .sub-main p { margin: 0; }
  .sub-title {
    overflow: hidden;
    font-size: 14px;
    font-weight: 500;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-bright);
  }
  .sub.paused .sub-title { color: var(--muted); }
  .sub-meta {
    font-size: 13px;
    color: var(--muted-2);
  }
  .part + .part::before {
    content: '·';
    margin: 0 6px;
  }
  .paused-note { color: var(--warning); }
  .sub-url {
    overflow: hidden;
    font-size: 12px;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--muted-2);
  }
  .sub-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }
  .icon-only { padding: 0 8px; border-color: transparent; color: var(--muted); }

  /* The label is the touch target; .switch itself is global. */
  .switch-target {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 44px;
    min-height: 44px;
    cursor: pointer;
  }
  .switch-row { cursor: pointer; }
  .switch-row .switch { justify-self: start; }

  /* ── Providers ───────────────────────────────────────────────────────── */
  .providers { gap: 0; }
  .provider {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 24px 0;
    border-bottom: 1px solid var(--border-soft);
  }
  .provider:first-child { padding-top: 0; }
  .provider:last-child { border-bottom: 0; }
  .provider-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
  }
  .provider-id {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .state {
    margin: 0;
    font-size: 14px;
    color: var(--muted);
  }
  .state strong {
    font-weight: 500;
    color: var(--text);
  }
  .state.attention { color: var(--warning); }
  /* Pasted logins stay unreadable to anyone looking at the screen. */
  .secret { width: 100%; box-sizing: border-box; resize: vertical; -webkit-text-security: disc; }
  .steps { display: grid; gap: 4px; margin: 0; padding-left: 18px; }
  .provider-note {
    margin: 0;
    max-width: 64ch;
    font-size: 14px;
    line-height: 1.5;
    color: var(--muted);
  }
  .provider-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  /* ── Skeletons (the global .sk does the pulse) ───────────────────────── */
  .sk-name { width: 40%; height: 12px; }
  .sk-meta { width: 4rem; height: 12px; justify-self: end; }
  .sk-label { width: 7rem; height: 12px; }
  .sk-control { width: 12rem; height: 12px; }
  .sk-sub { width: 25%; height: 10px; }
  .usage-row.skeleton { display: flex; justify-content: space-between; }
  .sub.skeleton { flex-direction: column; align-items: flex-start; gap: 8px; }

  /* ── Phones ──────────────────────────────────────────────────────────── */
  @media (max-width: 860px), (hover: none) and (pointer: coarse) {
    .page-header h1 { font-size: 28px; }
    .tab { flex-shrink: 0; }
    .row { grid-template-columns: 1fr; gap: 6px; padding: 12px 0; }
    .control input[type='text'],
    .control input[type='password'] { width: 100%; }
    .control.stack input { max-width: none; }
    .select { width: 100%; }
    .add-link { grid-template-columns: 1fr; }
    .add-link .btn-secondary { justify-self: start; }
    .sub { flex-wrap: wrap; }
    .sub-main { flex: 1 1 100%; }
    .sub-actions { width: 100%; justify-content: space-between; }
    .provider-actions > :global(button) { flex: 1 1 auto; }
    .usage-row {
      grid-template-columns: minmax(0, 1fr) auto;
      grid-template-areas:
        "name size"
        "bar bar";
      gap: 8px 12px;
    }
    .usage-share { display: none; }
    .provider-note, .hint { overflow-wrap: anywhere; }
    .total-figure { font-size: 24px; }
  }
</style>
