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

/** The track a card lets you hear. */
export const heard = (card: Card | undefined): PendingValidationDto | null =>
  card && 'track' in card && playable(card.track) ? card.track : null;
