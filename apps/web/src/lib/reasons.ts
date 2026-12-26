/**
 * A failure in plain words. Never shows the server's own text: a known reason is
 * spelled out, anything else is just "Couldn't <what you tried>." with a nudge
 * to try again.
 */
const KNOWN: [RegExp, string, boolean][] = [
  [/missing on disk/i, 'Its file is gone. Remove the track, or add the file again.', false],
  [/no staged file|provider_url/i, "There's no file for this track yet. Pick a YouTube version first.", false],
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
