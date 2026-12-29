/**
 * Shared audio-player types + the context key for the single, app-wide player.
 *
 * The player is mounted once in the shell (`App.svelte`), not inside a page, so
 * playback and the player bar survive navigation. Pages drive it through the
 * `GLOBAL_PLAYER` context. Types live here (a plain `.ts`) rather than in the
 * `.svelte` module so non-component files can import them.
 */

/** Minimal description of whatever is playing, built by the calling page. */
export interface PlayerTrack {
  id: number;
  title: string;
  artist: string;
  artwork: string | null;
  /** Seed for the generated pixel cover when `artwork` is missing or fails, e.g. `album:42`. */
  coverSeed?: string;
  durationSecs: number | null;
  /** Precomputed waveform peaks url (SoundCloud); enables the scrubber. */
  waveformUrl?: string | null;
  /** Spotify track URL — used to fetch album art on demand when artwork is null. */
  spotifyUrl?: string | null;
  /**
   * Which backend the audio comes from. Scopes both URL resolution and track
   * identity, so a library track and a SoundCloud like that happen to share a
   * numeric id are never confused.
   */
  source?: TrackSource;
  /** Seconds to skip, to start with the best part. Playing waits until it is known. */
  startAt?: number | Promise<number>;
  /** Where the audio is, for `sample`. */
  src?: string;
}

/** `version`: the better file on offer for the library track with that id.
 *  `sample`: something that isn't downloaded yet, with an id of its own. */
export type TrackSource = 'library' | 'soundcloud' | 'version' | 'sample';

/** iPadOS can identify as macOS. Keep iOS media on its native background-capable
 * output: routing it through an AudioContext makes playback depend on WebKit's
 * background Web Audio lifecycle. */
export function usesNativeAudio(): boolean {
  return typeof navigator !== 'undefined' &&
    (/iPad|iPhone|iPod/.test(navigator.userAgent) ||
      (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1));
}

/** What a parent gets back through `bind:this` on the player component. */
export interface PlayerHandle {
  toggle(track: PlayerTrack, queue?: PlayerTrack[]): Promise<void>;
  /** Toggle play/pause of the currently-loaded track (no-op if nothing is loaded). */
  playPause(): void;
  /** Rate the current library track; the rating it already has clears it. */
  rateCurrent(rating: 'liked' | 'disliked'): void;
  /** Ask to delete the current library track and its file. */
  deleteCurrent(): void;
  isCurrent(id: number, source?: TrackSource): boolean;
  isPlaying(id: number, source?: TrackSource): boolean;
  isResolving(id: number, source?: TrackSource): boolean;
}

/** Context key for the persistent, shell-mounted player. */
export const GLOBAL_PLAYER = Symbol('global-player');

/** The surface pages use to drive the persistent player. */
export interface GlobalPlayer {
  /** Start a track, optionally adopting `queue` for prev/next/shuffle. */
  play(track: PlayerTrack, queue?: PlayerTrack[]): void;
  isCurrent(id: number, source?: TrackSource): boolean;
  isPlaying(id: number, source?: TrackSource): boolean;
  isResolving(id: number, source?: TrackSource): boolean;
}
