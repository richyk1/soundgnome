import { createSyncSchedule, deleteSyncSchedule, downloadUrl, updateSyncSchedule, type PlaylistSyncDto } from '../api';
import { formatWhen, parseServerTime } from '../server-time';

export const isActive = (sync: PlaylistSyncDto) =>
  sync.last?.status === 'Running' || sync.last?.status === 'Pending';

/** "Today" loses its capital in the middle of a sentence, "Aug 12" keeps it. */
const lower = (text: string) => text.replace(/^(Today|Tomorrow|Yesterday)/, (day) => day.toLowerCase());

/** When something happened or will, for the middle of a sentence. */
export function whenText(value: string | null | undefined): string {
  const date = parseServerTime(value);
  return date ? lower(formatWhen(date)) : '';
}

export interface SyncStatus {
  text: string;
  tone: 'busy' | 'ok' | 'problem' | 'none';
}

/** How a playlist's sync stands, in a few words. */
export function syncStatus(sync: PlaylistSyncDto): SyncStatus {
  const last = sync.last;
  if (!last) return { text: sync.schedule_id != null ? 'Not synced yet' : '', tone: 'none' };
  const when = whenText(last.updated_at);
  switch (last.status) {
    case 'Pending':
      return { text: 'Waiting for another task', tone: 'busy' };
    case 'Running':
    case 'Cancelling':
      return {
        text: last.total ? `Syncing, ${last.progress.toLocaleString()} of ${last.total.toLocaleString()}` : 'Looking for new tracks',
        tone: 'busy',
      };
    case 'Failed':
      return { text: `Didn't finish, ${when}`, tone: 'problem' };
    case 'Cancelled':
      return { text: `Stopped, ${when}`, tone: 'none' };
    default:
      return { text: `Synced ${when}`, tone: 'ok' };
  }
}

/** Turn automatic syncing on or off. Turning it on starts the first sync at once. */
export async function setAutomatic(url: string, name: string, sync: PlaylistSyncDto): Promise<void> {
  if (sync.schedule_id != null) {
    await deleteSyncSchedule(sync.schedule_id);
    return;
  }
  // Returns the existing one when it was paused in Tools.
  const schedule = await createSyncSchedule({ url, label: name });
  if (!schedule.enabled) await updateSyncSchedule(schedule.id, { enabled: true });
  if (!isActive(sync)) await downloadUrl(url);
}
