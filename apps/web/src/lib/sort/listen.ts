import type { PlayerTrack } from '../player';
import type { PendingValidationDto } from '../types';
import { names, type Card } from './deck.svelte';

export const playable = (track: PendingValidationDto) => !!track.file_path;

export const toPlayer = (track: PendingValidationDto, source: 'library' | 'version' = 'library'): PlayerTrack => ({
  id: track.id,
  title: track.title,
  artist: names(track.artists),
  artwork: track.cover,
  coverSeed: `track:${track.id}`,
  durationSecs: track.duration,
  source,
});

/** What a card lets you hear: of two copies the one that would stay, or else the better version. */
export function heard(card: Card | undefined): PlayerTrack | null {
  if (!card) return null;
  if (card.kind === 'better') return toPlayer(card.offer.version.track, 'version');
  const track = card.kind === 'copies' ? card.sides.find((s) => s.track.id === card.keep)?.track : 'track' in card ? card.track : null;
  return track && playable(track) ? toPlayer(track) : null;
}
