// What the usage strip reads from the limits. The rules are the backend's
// (`usage.rs`), applied again here so the strip stays right between events.

import type { AgentView, Limit } from './types.ts';

export const FIVE_HOURS = 300;
export const WEEK = 7 * 24 * 60;

/**
 * Limits older than this, in seconds, are marked with their age: the backend
 * fetches every ten minutes, and a fetch may take half a minute.
 */
export const STALE_AFTER = 11 * 60;

/** A limit's use now: once its reset has passed, none until the next fetch. */
export function liveUsed(limit: Limit, now: number): number {
  return limit.reset > 0 && limit.reset <= now ? 0 : limit.used;
}

/**
 * The five-hour and the weekly limit that stand for an agent. Antigravity has
 * two pools; the one its default model draws on counts.
 */
export function headline(
  view: AgentView,
  defaultModel: string,
): { fiveHour: Limit | undefined; week: Limit | undefined } {
  let limits = view.usage?.limits ?? [];
  if (view.agent === 'antigravity') {
    const pool = /claude|gpt/i.test(defaultModel) ? 'claude and gpt' : 'gemini';
    limits = limits.filter((limit) => limit.group.toLowerCase() === pool);
  }
  return {
    fiveHour: limits.find((limit) => limit.minutes === FIVE_HOURS),
    week: limits.find((limit) => limit.minutes === WEEK),
  };
}

/** How full a limit is, for its colour. `low` is the low-quota threshold. */
export function level(used: number, low: number): 'ok' | 'filling' | 'low' {
  if (used >= low) return 'low';
  return used >= 70 ? 'filling' : 'ok';
}

/** Whether the shown limits may be out of date, so their age is to be shown. */
export function isStale(view: AgentView, now: number): boolean {
  return view.usage !== null && (view.error !== null || now - view.usage.fetched > STALE_AFTER);
}

/** A length of time as `2d 3h`, `4h 05m` or `45m`. */
export function span(seconds: number): string {
  const total = Math.max(0, Math.floor(seconds));
  const days = Math.floor(total / 86_400);
  const hours = Math.floor(total / 3600) % 24;
  const minutes = Math.floor(total / 60) % 60;
  if (days > 0) return `${days}d ${hours}h`;
  if (hours > 0) return `${hours}h ${String(minutes).padStart(2, '0')}m`;
  return `${minutes}m`;
}

/** How long ago a time was, in seconds since 1970. */
export function ago(then: number, now: number): string {
  const seconds = now - then;
  if (seconds < 60) return 'just now';
  if (seconds >= 172_800) return `${Math.floor(seconds / 86_400)}d ago`;
  return `${span(seconds)} ago`;
}

/** When a limit resets: the time left and the local time, or the CLI's words. */
export function resetText(limit: Limit, now: number): string {
  if (limit.reset <= 0) return limit.note;
  if (limit.reset <= now) return 'has reset';
  const date = new Date(limit.reset * 1000);
  const time = date.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
  const today = date.toDateString() === new Date(now * 1000).toDateString();
  const when = today
    ? time
    : `${date.toLocaleDateString([], { weekday: 'short', month: 'short', day: 'numeric' })}, ${time}`;
  return `resets in ${span(limit.reset - now)} (${when})`;
}
