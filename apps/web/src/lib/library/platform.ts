const NAMES: Record<string, string> = {
  spotify: 'Spotify',
  soundcloud: 'SoundCloud',
  youtubemusic: 'YouTube Music',
  youtube: 'YouTube',
  bandcamp: 'Bandcamp',
  hypeddit: 'Hypeddit',
  musicbrainz: 'MusicBrainz',
};

/** A platform id as people write it: "youtubemusic" becomes "YouTube Music". */
export function platformLabel(platform: string): string {
  return NAMES[platform.toLowerCase()] ?? (platform ? platform[0].toUpperCase() + platform.slice(1) : platform);
}
