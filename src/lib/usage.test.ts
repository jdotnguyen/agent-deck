import { describe, expect, test } from 'vitest';
import type { Agent, AgentView, Limit } from './types.ts';
import { ago, headline, isStale, level, liveUsed, resetText, span, WEEK } from './usage.ts';

const NOW = 1_800_000_000;

function limit(label: string, minutes: number, used: number, group = '', reset = 0): Limit {
  return { group, label, used, reset, minutes, note: '' };
}

function view(agent: Agent, limits: Limit[], fetched = NOW): AgentView {
  return {
    agent,
    installed: true,
    fetching: false,
    error: null,
    usage: { fetched, limits, extra: [] },
  };
}

describe('the headline limits', () => {
  test('the overall week stands for Claude, not a model’s own', () => {
    const { fiveHour, week } = headline(
      view('claude', [
        limit('5 hour', 300, 17),
        limit('Week', WEEK, 47),
        limit('Week · Fable', WEEK, 99),
      ]),
      'fable',
    );
    expect([fiveHour?.used, week?.used]).toEqual([17, 47]);
  });

  test('Antigravity shows the pool its default model draws on', () => {
    const pools = view('antigravity', [
      limit('5 hour', 300, 1, 'Gemini'),
      limit('Week', WEEK, 26, 'Gemini'),
      limit('5 hour', 300, 2, 'Claude and GPT'),
      limit('Week', WEEK, 47, 'Claude and GPT'),
    ]);
    expect(headline(pools, '').week?.used).toBe(26);
    expect(headline(pools, 'gemini-4-neon').week?.used).toBe(26);
    expect(headline(pools, 'Claude Opus 5.5').week?.used).toBe(47);
    expect(headline(pools, 'gpt-oss-120b').fiveHour?.used).toBe(2);
  });

  test('an agent with no limits has none', () => {
    const none = { ...view('codex', []), usage: null };
    expect(headline(none, '')).toEqual({ fiveHour: undefined, week: undefined });
  });
});

describe('freshness', () => {
  test('Reset time passes', () => {
    const at = limit('5 hour', 300, 80, '', NOW + 60);
    expect(liveUsed(at, NOW)).toBe(80);
    expect(liveUsed(at, NOW + 60)).toBe(0);
    expect(resetText(at, NOW + 61)).toBe('has reset');
  });

  test('a limit with no reset time keeps its use', () => {
    expect(liveUsed(limit('Week', WEEK, 30), NOW)).toBe(30);
  });

  test('limits are marked once a fetch fails or is overdue', () => {
    const fresh = view('claude', [], NOW - 600);
    expect(isStale(fresh, NOW)).toBe(false);
    expect(isStale({ ...fresh, error: 'timed out' }, NOW)).toBe(true);
    expect(isStale(view('claude', [], NOW - 700), NOW)).toBe(true);
    expect(isStale({ ...fresh, usage: null, error: 'timed out' }, NOW)).toBe(false);
  });
});

describe('words', () => {
  test('lengths of time', () => {
    expect([span(45), span(3_900), span(90_000)]).toEqual(['0m', '1h 05m', '1d 1h']);
    expect([ago(NOW - 30, NOW), ago(NOW - 7_200, NOW), ago(NOW - 400_000, NOW)]).toEqual([
      'just now',
      '2h 00m ago',
      '4d ago',
    ]);
  });

  test('the CLI’s own words stand in for a reset time that could not be read', () => {
    expect(resetText({ ...limit('Week', WEEK, 1), note: 'resets soon' }, NOW)).toBe('resets soon');
    expect(resetText(limit('Week', WEEK, 1, '', NOW + 3_900), NOW)).toMatch(/^resets in 1h 05m \(/);
  });

  test('colour levels follow the low-quota threshold', () => {
    expect([level(10, 90), level(70, 90), level(90, 90), level(80, 75)]).toEqual([
      'ok',
      'filling',
      'low',
      'low',
    ]);
  });
});
