import { originalAudio, versionAudio } from '../api';
import type { PlayerTrack } from '../player';
import type { PendingValidationDto } from '../types';
import { deck, names, versionUrl, type Card } from './deck.svelte';

export const playable = (track: PendingValidationDto) => !!track.file_path;

export const toPlayer = (track: PendingValidationDto, source: 'library' | 'version' = 'library'): PlayerTrack => ({
  id: track.id,
  title: track.title,
  artist: names(track.artists),
  artwork: track.cover,
  coverSeed: `track:${track.id}`,
  durationSecs: track.duration,
  startAt: deck.bestParts.get(track.id),
  source,
});

/** Samples count on from their track, so that each version is a track of its own. */
const SAMPLES = 1000;

/** A clip of a blocked track, if there is one. */
export const original = (track: PendingValidationDto): PlayerTrack | null =>
  deck.originals.get(track.id)
    ? { ...toPlayer(track), id: track.id * SAMPLES, durationSecs: null, startAt: undefined, source: 'sample', src: originalAudio(track.id) }
    : null;

/** The version of a blocked track that is on the card. */
export function offered(card: Card & { kind: 'blocked' }): PlayerTrack | null {
  const version = deck.versionOf(card);
  const url = version && versionUrl(version);
  if (!version || !url) return null;
  return {
    id: card.track.id * SAMPLES + card.at + 1,
    title: version.title,
    artist: names(version.artists),
    artwork: version.cover ?? card.track.cover,
    coverSeed: `track:${card.track.id}`,
    durationSecs: null,
    source: 'sample',
    src: versionAudio(url),
  };
}

/** Everything a card lets you hear, with what Space plays first: of two copies the one
 *  that would stay, or else the better or the offered version. */
export function sounds(card: Card | undefined): PlayerTrack[] {
  if (!card) return [];
  if (card.kind === 'better') return [toPlayer(card.offer.version.track, 'version'), toPlayer(card.offer.yours.track)];
  if (card.kind === 'blocked') return [offered(card), original(card.track)].filter((t) => t !== null);
  const track = card.kind === 'copies' ? card.sides.find((s) => s.track.id === card.keep)?.track : 'track' in card ? card.track : null;
  return track && playable(track) ? [toPlayer(track)] : [];
}

export const heard = (card: Card | undefined): PlayerTrack | null => sounds(card)[0] ?? null;
