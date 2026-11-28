// Pure formatting and threshold rules for the session HUD bar.

import type { Agent, Snippet } from './types.ts';

export const DEFAULT_CLEAR_AT = 75;
export const DEFAULT_SNIPPETS: Snippet[] = [{ label: '/compact', command: '/compact' }];

/** Formats a token count compactly: `850`, `132k`, `1.0M`. */
export function formatTokens(tokens: number): string {
  const n = Math.max(0, Math.round(tokens));
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
  if (n >= 1_000) return `${Math.round(n / 1_000)}k`;
  return String(n);
}

/** Context window fill percentage, clamped to 0..100. */
export function contextPercent(used: number, window: number): number {
  if (window <= 0) return 0;
  return Math.min(100, Math.max(0, Math.round((used / window) * 100)));
}

/** Visual urgency level for context usage against the `clearAt` threshold. */
export function contextLevel(percent: number, clearAt: number): 'ok' | 'filling' | 'clear' {
  if (percent >= clearAt) return 'clear';
  if (percent >= Math.max(0, clearAt - 15)) return 'filling';
  return 'ok';
}

const AGY_SUFFIX = /^(.+?)(?:-|\s*\()(low|medium|high|xhigh|max)\)?$/i;

/** Splits Antigravity's combined model+effort string (e.g. `gemini-4-neon-medium`). */
export function splitAntigravityModel(raw: string): { model: string; effort: string | null } {
  const trimmed = raw.trim();
  const match = AGY_SUFFIX.exec(trimmed);
  if (!match) return { model: trimmed, effort: null };
  return { model: match[1].trim(), effort: match[2].toLowerCase() };
}

/** Native command that clears/resets a conversation in the agent's CLI. */
export function clearCommand(agent: Agent): string | null {
  switch (agent) {
    case 'claude':
    case 'antigravity':
      return '/clear';
    case 'codex':
      return '/new';
    case 'shell':
      return null;
  }
}

export interface HudInputs {
  agent: Agent;
  tabModel: string | null;
  tabEffort: string | null;
  liveModel: string | null;
  liveEffort: string | null;
  defaultModel: string | null;
  defaultEffort: string | null;
}

/** Effective model name and effort level shown in the HUD. */
export function resolveHudModelEffort(inputs: HudInputs): {
  model: string | null;
  effort: string | null;
} {
  const rawModel = inputs.liveModel || inputs.tabModel || inputs.defaultModel || null;
  if (inputs.agent === 'antigravity' && rawModel) {
    const split = splitAntigravityModel(rawModel);
    return {
      model: split.model,
      effort: split.effort ?? inputs.liveEffort ?? inputs.tabEffort ?? inputs.defaultEffort ?? null,
    };
  }
  return {
    model: rawModel,
    effort: inputs.liveEffort || inputs.tabEffort || inputs.defaultEffort || null,
  };
}
