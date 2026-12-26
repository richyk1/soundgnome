import { formatWhen, parseServerTime } from '../server-time';

export const plural = (n: number, one: string, many = `${one}s`): string => `${n} ${n === 1 ? one : many}`;

/** "a, b and c" */
export function joinList(items: string[]): string {
  if (items.length < 2) return items.join('');
  return `${items.slice(0, -1).join(', ')} and ${items[items.length - 1]}`;
}

/** Seconds as m:ss. */
export function clock(seconds: number | null): string | null {
  if (seconds == null) return null;
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;
}

/** A server timestamp as people say it ("3 hours ago", "Yesterday", "Aug 20"). `inline` lowercases "Yesterday" for use mid-sentence. */
export function when(value: string | null, inline = false): string | null {
  const date = parseServerTime(value);
  if (!date) return null;
  const text = formatWhen(date, { precise: false });
  return inline && text === 'Yesterday' ? 'yesterday' : text;
}
