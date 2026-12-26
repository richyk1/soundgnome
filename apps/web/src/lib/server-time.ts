/** The server stores UTC timestamps without a zone ("2026-08-20 20:34:07.067967831"). */
export function parseServerTime(value: string | null | undefined): Date | null {
  if (!value) return null;
  let iso = value.trim().replace(' ', 'T').replace(/(\.\d{3})\d+/, '$1');
  if (!/(Z|[+-]\d\d:?\d\d)$/i.test(iso)) iso += 'Z';
  const date = new Date(iso);
  return Number.isNaN(date.getTime()) ? null : date;
}

const startOfDay = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();

/**
 * A moment as a person says it: "12 min ago", "Yesterday at 3:00 PM",
 * "Tomorrow at 3:00 AM", "Aug 20". `precise` keeps the time of day for
 * anything within a week; without it, days-old moments are just the day.
 */
export function formatWhen(date: Date, { now = new Date(), precise = true } = {}): string {
  const diff = date.getTime() - now.getTime();
  const future = diff > 0;
  const minutes = Math.round(Math.abs(diff) / 60_000);
  if (minutes < 1) return future ? 'in a moment' : 'just now';
  if (minutes < 60) return future ? `in ${minutes} min` : `${minutes} min ago`;

  const time = date.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
  const days = Math.round((startOfDay(date) - startOfDay(now)) / 86_400_000);
  if (days === 0) {
    if (future) return `Today at ${time}`;
    const hours = Math.floor(minutes / 60);
    return `${hours} ${hours === 1 ? 'hour' : 'hours'} ago`;
  }
  const at = (day: string) => (precise ? `${day} at ${time}` : day);
  if (days === 1) return at('Tomorrow');
  if (days === -1) return at('Yesterday');
  if (Math.abs(days) < 7) return at(date.toLocaleDateString([], { weekday: 'long' }));
  const day = date.toLocaleDateString([], {
    month: 'short',
    day: 'numeric',
    year: date.getFullYear() === now.getFullYear() ? undefined : 'numeric',
  });
  return future && precise ? `${day} at ${time}` : day;
}

/** Full local date and time, for tooltips and detail lines. */
export function formatFull(date: Date): string {
  return date.toLocaleString([], { dateStyle: 'medium', timeStyle: 'short' });
}
