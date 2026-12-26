/**
 * The few schedules a person would pick, read from and written to the server's
 * 6-field cron string (seconds minutes hours day month weekday, in UTC).
 * Anything else parses to null and must be left exactly as it was.
 */
export type Schedule =
  | { kind: 'daily'; hour: number; minute: number }
  | { kind: 'hours'; every: number }
  | { kind: 'weekly'; day: number; hour: number; minute: number }; // day: 0 = Sunday

/** Steps that divide the day evenly, so there is no short gap at midnight. */
export const HOUR_STEPS = [1, 2, 3, 4, 6, 8, 12];

const DAYS = ['SUN', 'MON', 'TUE', 'WED', 'THU', 'FRI', 'SAT'];
const MINUTES_PER_DAY = 1440;
const MINUTES_PER_WEEK = 7 * MINUTES_PER_DAY;
const NUMBER = /^\d{1,2}$/;

export function parseCron(expression: string): Schedule | null {
  const fields = expression.trim().split(/\s+/);
  if (fields.length !== 6) return null;
  const [second, minute, hour, dayOfMonth, month, weekday] = fields;
  if (second !== '0' || dayOfMonth !== '*' || month !== '*') return null;

  if (minute === '0' && weekday === '*') {
    if (hour === '*') return { kind: 'hours', every: 1 };
    const step = /^\*\/(\d{1,2})$/.exec(hour);
    if (step && HOUR_STEPS.includes(+step[1])) return { kind: 'hours', every: +step[1] };
  }

  if (!NUMBER.test(minute) || !NUMBER.test(hour) || +minute > 59 || +hour > 23) return null;
  if (weekday === '*') return { kind: 'daily', hour: +hour, minute: +minute };
  const day = DAYS.indexOf(weekday.toUpperCase());
  return day < 0 ? null : { kind: 'weekly', day, hour: +hour, minute: +minute };
}

export function buildCron(schedule: Schedule): string {
  switch (schedule.kind) {
    case 'hours':
      return schedule.every === 1 ? '0 0 * * * *' : `0 0 */${schedule.every} * * *`;
    case 'daily':
      return `0 ${schedule.minute} ${schedule.hour} * * *`;
    case 'weekly':
      return `0 ${schedule.minute} ${schedule.hour} * * ${DAYS[schedule.day]}`;
  }
}

/** Moves a daily or weekly schedule's clock by `minutes`, carrying into the weekday. */
export function shiftSchedule(schedule: Schedule, minutes: number): Schedule {
  if (schedule.kind === 'hours') return schedule;
  const wrap = (value: number, size: number) => ((value % size) + size) % size;
  if (schedule.kind === 'daily') {
    const total = wrap(schedule.hour * 60 + schedule.minute + minutes, MINUTES_PER_DAY);
    return { kind: 'daily', hour: Math.floor(total / 60), minute: total % 60 };
  }
  const total = wrap(
    schedule.day * MINUTES_PER_DAY + schedule.hour * 60 + schedule.minute + minutes,
    MINUTES_PER_WEEK,
  );
  const inDay = total % MINUTES_PER_DAY;
  return {
    kind: 'weekly',
    day: Math.floor(total / MINUTES_PER_DAY),
    hour: Math.floor(inDay / 60),
    minute: inDay % 60,
  };
}
