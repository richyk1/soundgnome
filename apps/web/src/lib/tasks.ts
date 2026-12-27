/** Reading a task the way a person would, for Activity. */
import { platformLabel } from './library/platform';
import { trackName } from './reasons';
import type { TaskDto, TaskTrackValidationDto } from './types';

export const count = (n: number) => n.toLocaleString();

export const isActive = (task: TaskDto) =>
  task.status === 'Pending' || task.status === 'Running' || task.status === 'Cancelling';

/** The server fails whatever a previous run left behind with exactly this error. */
export const isStopped = (task: TaskDto) =>
  task.status === 'Failed' && (task.error?.startsWith('Interrupted by a server restart') ?? false);

function parseLabel(task: TaskDto) {
  const raw = task.label?.trim() ?? '';
  const tagged = /^\[([^\]]+)\]\s*(.*)$/.exec(raw);
  const platform = tagged ? tagged[1] : task.source_platform;
  return {
    name: tagged ? tagged[2] : raw,
    platform: platform ? platformLabel(platform.replace(/[_\s]/g, '')) : null,
  };
}

export function taskTitle(task: TaskDto): string {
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
    case 'ApproveMatches': return 'Add matched tracks';
    case 'ReferenceAudit': return 'Check links online';
    case 'FindImages':
    case 'LibraryChange': return name || 'Library change';
    case 'ReviewTracks': return 'Reviewed tracks';
    case 'SpotifyNight': return 'Nightly downloads from Spotify';
    case 'RestoreFile': return `Restore ${name || 'a missing file'}`;
    case 'SyncPlaylist': return name ? `Sync ${name}` : 'Sync a playlist';
    case 'SyncArtist': return name ? `Sync ${name}` : 'Sync an artist';
    case 'SyncAlbum': return name ? `Sync ${name}` : 'Sync an album';
    default: return name ? `Download ${trackName(name)}` : 'Download a track';
  }
}

/** The platform, unless the title already says it. */
export function platformNote(task: TaskDto): string | null {
  const { platform } = parseLabel(task);
  return platform && !taskTitle(task).toLowerCase().includes(platform.toLowerCase()) ? platform : null;
}

function unit(task: TaskDto): string {
  switch (task.task_type) {
    case 'IngestDir': return 'files';
    case 'ReferenceAudit': return 'links';
    case 'FindImages': return task.label?.includes('album') ? 'albums' : 'artists';
    default: return 'tracks';
  }
}

export const fraction = (task: TaskDto) =>
  task.total ? `${count(task.progress)} of ${count(task.total)} ${unit(task)}` : null;

/** How far along, 0 to 1: the AI pass counts on its own until downloading begins. */
export function share(task: TaskDto): number | null {
  const ai = task.stats?.ai_curation;
  if (ai?.total && task.progress === 0) return Math.min(1, ai.processed / ai.total);
  return task.total ? Math.min(1, task.progress / task.total) : null;
}

/** Whether running it once more could do anything. Tracks that were added stay added. */
export function canRerun(task: TaskDto): boolean {
  if (!task.can_retry || isActive(task)) return false;
  const once = ['ApproveMatches', 'DownloadTrack', 'RestoreFile', 'IngestDir'].includes(task.task_type);
  return !once || task.status !== 'Completed' || (task.stats?.errors.length ?? 0) > 0;
}

export interface Part { text: string; tone?: 'error' }

/** What a task got done so far, in a few words. */
export function result(task: TaskDto): Part[] {
  const s = task.stats;
  if (!s) return [];
  const parts: Part[] = [];
  const add = (n: number, text: string, tone?: 'error') => { if (n > 0) parts.push({ text: `${count(n)} ${text}`, tone }); };
  if (s.backfill) {
    add(s.backfill.ok, s.backfill.kind === 'artwork' ? 'embedded' : 'fingerprinted');
    add(s.backfill.skipped, 'skipped');
    add(s.backfill.errors, 'failed', 'error');
    return parts;
  }
  if (task.task_type === 'FindImages') {
    add(s.downloaded, 'found');
    add(s.skipped, 'not found');
    return parts;
  }
  if (task.task_type === 'LibraryChange') return parts;
  if (task.task_type === 'SpotifyNight') {
    add(s.downloaded, 'downloaded');
    add(s.to_validate, 'to review');
    add(s.skipped, 'kept as they were');
    add(s.errors.length, 'failed', 'error');
    return parts;
  }
  add(s.downloaded, 'added');
  add(s.to_validate, 'to review');
  add(s.removed, 'removed');
  add(s.skipped, task.task_type === 'ApproveMatches' ? 'skipped' : 'already in your library');
  add(s.waiting, 'waiting for the nightly downloads');
  add(s.unlinked, 'not in the playlist anymore');
  add(s.errors.length, 'failed', 'error');
  return parts;
}

/** The outcome of a finished task. */
export function summary(task: TaskDto): Part[] {
  const parts = result(task);
  if (task.status === 'Failed') return [{ text: "Didn't finish", tone: 'error' }, ...parts];
  if (task.status === 'Cancelled') {
    const at = task.progress > 0 ? fraction(task) : null;
    return [{ text: at ? `Stopped at ${at}` : 'Stopped' }, ...parts];
  }
  if (parts.length > 0 || task.task_type === 'LibraryChange') return parts;
  if (task.task_type === 'ReferenceAudit' && task.total) return [{ text: `${count(task.total)} links checked` }];
  return [{ text: 'Nothing new' }];
}

const names = (list: TaskTrackValidationDto[], total: number) => {
  const shown = list.map((t) => trackName(t.track)).reverse();
  const more = total - shown.length;
  return shown.length === 0 ? null : `${shown.join(', ')}${more > 0 ? ` and ${count(more)} more` : ''}`;
};

/** The latest things a task dealt with, by name. */
export function latest(task: TaskDto): string | null {
  const s = task.stats;
  if (!s) return null;
  if (s.added_tracks.length > 0) return names(s.added_tracks, s.downloaded);
  if (s.removed_tracks.length > 0) return names(s.removed_tracks, s.removed);
  if (s.to_validate_tracks.length > 0) return `To review: ${names(s.to_validate_tracks, s.to_validate)}`;
  return null;
}

export function reviewReason(reason: string | null): string {
  switch (reason) {
    case 'soundcloud_drm_protected': return 'Copy-protected on SoundCloud';
    case 'metadata_partial_match': return 'Not sure about the match';
    case 'metadata_no_match': return 'No match found';
    default: return 'Needs a look';
  }
}
