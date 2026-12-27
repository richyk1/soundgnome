import type { PlayerTrack } from '../player';
import type { PendingValidationDto } from '../types';
import { names, type Card } from './deck.svelte';

export const playable = (track: PendingValidationDto) => !!track.file_path;

export const toPlayer = (track: PendingValidationDto): PlayerTrack => ({
  id: track.id,
  title: track.title,
  artist: names(track.artists),
  artwork: track.cover,
  coverSeed: `track:${track.id}`,
  durationSecs: track.duration,
  source: 'library',
});

/** The track a card lets you hear; of two copies, the one that would stay. */
export function heard(card: Card | undefined): PendingValidationDto | null {
  if (!card) return null;
  const track = card.kind === 'copies' ? card.sides.find((s) => s.track.id === card.keep)?.track : 'track' in card ? card.track : null;
  return track && playable(track) ? track : null;
}
