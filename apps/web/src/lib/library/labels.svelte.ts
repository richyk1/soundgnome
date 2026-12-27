import { getPlaylistLabels, type PlaylistLabelDto } from '../api';

/** The liked songs and synced playlists each track is in. Kept apart from the tracks:
 *  one small list serves every table. */
type Label = Omit<PlaylistLabelDto, 'track_ids'>;

const STALE_MS = 60_000;
const NONE: Label[] = [];

let byTrack: Map<number, Label[]> = $state.raw(new Map());
let fetchedAt = 0;
let loading: Promise<void> | null = null;

export const labelsOf = (trackId: number): Label[] => byTrack.get(trackId) ?? NONE;

export function loadLabels(force = false): Promise<void> {
  if (loading) return loading;
  if (!force && Date.now() - fetchedAt < STALE_MS) return Promise.resolve();
  return (loading = (async () => {
    try {
      const found = new Map<number, Label[]>();
      for (const { track_ids, ...label } of await getPlaylistLabels()) {
        for (const id of track_ids) found.set(id, [...(found.get(id) ?? NONE), label]);
      }
      byTrack = found;
      fetchedAt = Date.now();
    } catch {
      // The tracks are fine without them; the next table tries again.
    } finally {
      loading = null;
    }
  })());
}
