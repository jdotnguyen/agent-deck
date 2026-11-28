import { describe, expect, test } from 'vitest';
import {
  clearCommand,
  contextLevel,
  contextPercent,
  formatTokens,
  resolveHudModelEffort,
  splitAntigravityModel,
} from './hud.ts';

describe('Session HUD helpers', () => {
  test('formatTokens formats small, kilo, and mega token counts', () => {
    expect(formatTokens(850)).toBe('850');
    expect(formatTokens(132_000)).toBe('132k');
    expect(formatTokens(151_400)).toBe('151k');
    expect(formatTokens(1_000_000)).toBe('1.0M');
  });

  test('contextPercent and contextLevel classify ok, filling, and clear', () => {
    expect(contextPercent(132_000, 200_000)).toBe(66);
    expect(contextPercent(151_000, 1_000_000)).toBe(15);
    expect(contextPercent(112_000, 475_000)).toBe(24);
    expect(contextPercent(250_000, 200_000)).toBe(100);

    expect(contextLevel(45, 75)).toBe('ok');
    expect(contextLevel(60, 75)).toBe('filling');
    expect(contextLevel(74, 75)).toBe('filling');
    expect(contextLevel(75, 75)).toBe('clear');
    expect(contextLevel(92, 75)).toBe('clear');
  });

  test('splitAntigravityModel separates hyphenated and parenthesized efforts', () => {
    expect(splitAntigravityModel('gemini-4-neon-medium')).toEqual({
      model: 'gemini-4-neon',
      effort: 'medium',
    });
    expect(splitAntigravityModel('Gemini Pro (High)')).toEqual({
      model: 'Gemini Pro',
      effort: 'high',
    });
    expect(splitAntigravityModel('gemini-flash')).toEqual({
      model: 'gemini-flash',
      effort: null,
    });
  });

  test('resolveHudModelEffort prefers live transcript over tab override over CLI default', () => {
    expect(
      resolveHudModelEffort({
        agent: 'claude',
        tabModel: 'sonnet',
        tabEffort: 'high',
        liveModel: 'claude-sonnet-5-5',
        liveEffort: null,
        defaultModel: 'opus',
        defaultEffort: 'medium',
      }),
    ).toEqual({ model: 'claude-sonnet-5-5', effort: 'high' });

    expect(
      resolveHudModelEffort({
        agent: 'antigravity',
        tabModel: null,
        tabEffort: null,
        liveModel: 'gemini-4-neon-medium',
        liveEffort: null,
        defaultModel: null,
        defaultEffort: null,
      }),
    ).toEqual({ model: 'gemini-4-neon', effort: 'medium' });
  });

  test('clearCommand returns native command per agent', () => {
    expect(clearCommand('claude')).toBe('/clear');
    expect(clearCommand('antigravity')).toBe('/clear');
    expect(clearCommand('codex')).toBe('/new');
    expect(clearCommand('shell')).toBeNull();
  });
});
