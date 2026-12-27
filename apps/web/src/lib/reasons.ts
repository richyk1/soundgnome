/**
 * A failure in plain words. Never shows the server's own text: a known reason is
 * spelled out, anything else is just "Couldn't <what you tried>." with a nudge
 * to try again.
 */
const KNOWN: [RegExp, string, boolean][] = [
  [/missing on disk/i, 'Its file is gone. Remove the track, or add the file again.', false],
  [/no staged file|provider_url/i, "There's no file for this track yet. Pick another version first.", false],
  [/no downloadable source/i, "That version can't be downloaded. Pick another one.", false],
  [/forbidden|\b403\b|read-only/i, "You don't have permission to change the library.", false],
  [/disk is full|no space left/i, 'The disk is full.', false],
  [/failed to fetch|networkerror|network error|timed? ?out|bad gateway|\b50[234]\b/i, "The server didn't respond.", true],
  [/not configured|api key/i, "AI isn't set up yet.", false],
];

/** `retryHint: false` when the screen already has its own "Try again" button. */
export function failure(what: string, error?: unknown, retryHint = true): string {
  const raw = error instanceof Error ? error.message : error == null ? '' : String(error);
  const known = KNOWN.find(([pattern]) => pattern.test(raw));
  const reason = known ? ` ${known[1]}` : '';
  const retry = retryHint && (!known || known[2]) ? ' Try again.' : '';
  return `Couldn't ${what}.${reason}${retry}`;
}

/** Drops the server's "custom error: " prefixes. */
export const stripPrefix = (message: string) => message.replace(/^(custom error:\s*)+/i, '').trim();

const waitText = (seconds: number) => {
  if (seconds < 90) return 'a minute';
  if (seconds < 5400) return `${Math.round(seconds / 60)} minutes`;
  if (seconds >= 72000 && seconds <= 129600) return 'a day';
  if (seconds < 72000) return `${Math.round(seconds / 3600)} hours`;
  return `${Math.round(seconds / 86400)} days`;
};

/**
 * What a raw downloader or server message means for the person. The raw text
 * can be copied from a task's page in Activity. Unknown messages say so.
 */
export function plain(raw: string): string {
  const m = stripPrefix(raw);
  let hit: RegExpExecArray | null;
  if ((hit = /^(\w[\w ]*?) is rate limiting.*?wait (\d+)s/i.exec(m))) return `${hit[1]} is limiting requests. Try again in ${waitText(+hit[2])}.`;
  if (/Interrupted by a server restart/i.test(m)) return 'Stopped before finishing';
  if (/Spotify is rate limiting/i.test(m)) return 'Spotify says too much is being downloaded. Downloads are paused.';
  if (/Spotify login|Spotify credentials/i.test(m)) return "Spotify didn't accept the sign-in. Connect it again in Tools.";
  if (/no audio candidate|refused the license|no Ogg Vorbis stream|region-restricted/i.test(m)) return "Spotify won't provide this track here (restricted in your region, or unavailable).";
  if (/audio key request failed|audio stream open failed|session connect failed/i.test(m)) return "Spotify didn't respond. Try again later.";
  if ((hit = /only (\d+) kbps/i.exec(m))) return `YouTube only has a ${hit[1]} kbps version, which is too low to keep.`;
  if (/Sign in to confirm your age/i.test(m)) return 'YouTube only plays this video to a signed-in account (age restricted).';
  if (/blocked due to the claimed content|blocked.*copyright/i.test(m)) return 'The video is blocked by a copyright claim.';
  if (/Video unavailable/i.test(m)) return 'The video is no longer available.';
  if (/Deadline expired|timed out|timeout/i.test(m)) return 'The download took too long.';
  if ((hit = /UnsupportedFormat\("(\w+)"\)/.exec(m))) return `This kind of file (${hit[1]}) isn't supported yet.`;
  if (/NoTag|no id3 tag/i.test(m)) return "The file has no tags to read.";
  if (/Mp4TagError|FileDecoding|no audio tracks|Failed to read audio tags/i.test(m)) return 'The file is damaged or has no audio.';
  if (/NUL byte|Failed to create library folder/i.test(m)) return "The artist or album name has a character that can't be used in a folder name.";
  if (/No such file or directory|Failed to move file|Failed to stage/i.test(m)) return "The file couldn't be found.";
  if (/^process error$/i.test(m)) return 'The download failed.';
  return 'Something went wrong.';
}

/** A track as a person would say it: no file extension, video id or "(Unknown)". */
export const trackName = (raw: string) =>
  raw
    .replace(/\s*\[[\w-]{11}\]\.\w{2,4}$/, '')
    .replace(/\.(opus|m4a|mp3|flac|wav|ogg|webm|aac)$/i, '')
    // The server appends the release date: "(2024-10-27T19:06:55Z)", "(2023-07-21)".
    .replace(/\s*\(\d{4}(-\d{2}){0,2}(T[\d:.]+Z?)?\)$/, '')
    .replace(/\s+by\s+\(Unknown\)$/i, '')
    .replace(/\s*\(Unknown\)$/i, '')
    .trim() || 'Unknown track';
