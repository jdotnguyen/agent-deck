// Session HUD bar: model, effort, context meter, clear cue, and 1-click reset.

import { expect, type Page } from '@playwright/test';
import type { AgentOptions } from '../src/lib/types.ts';
import { calls, DECK, FPS, group, open, tab, tabRow, test } from './deck.ts';

const OPTIONS: AgentOptions[] = [
  {
    agent: 'claude',
    installed: true,
    models: { defaultModel: 'opus', defaultEffort: 'high', defaultEfforts: ['high'], models: [] },
  },
  {
    agent: 'codex',
    installed: true,
    models: { defaultModel: 'gpt-6.2-astra', defaultEffort: 'xhigh', defaultEfforts: [], models: [] },
  },
  {
    agent: 'antigravity',
    installed: true,
    models: { defaultModel: 'gemini-4-neon-medium', defaultEffort: null, defaultEfforts: [], models: [] },
  },
];

const hud = (page: Page) => page.getByRole('region', { name: 'Session status' });

test('shows agent, model, effort, and live context meter across Claude, Codex, Antigravity, and hides on shell', async ({
  page,
}) => {
  const claudeTab = { ...tab('t-claude', 'g1', 'claude', 'Claude Code', FPS), model: 'sonnet', effort: 'high' };
  const codexTab = tab('t-codex', 'g1', 'codex', 'Codex', FPS);
  const agyTab = tab('t-agy', 'g2', 'antigravity', 'Antigravity', DECK);
  const shellTab = { ...tab('t-shell', 'g1', 'shell', 'Dev server', FPS), command: 'npm run dev' };

  await open(page, {
    app: {
      state: {
        groups: [group('g1', 'js-fps', FPS), group('g2', 'agent-deck', DECK)],
        tabs: [claudeTab, codexTab, agyTab, shellTab],
        activeTab: 't-claude',
        recentFolders: [FPS, DECK],
      },
      starts: ['t-claude', 't-codex', 't-agy', 't-shell'],
      settings: { scrollback: 5_000, lowQuota: 90, clearAt: 75 },
    },
    options: OPTIONS,
    telemetry: {
      't-codex': {
        tab: 't-codex',
        model: 'gpt-6.2-astra',
        effort: 'xhigh',
        contextUsed: 112_000,
        contextWindow: 475_000,
      },
      't-agy': {
        tab: 't-agy',
        model: 'gemini-4-neon-medium',
        effort: null,
        contextUsed: 151_000,
        contextWindow: 1_000_000,
      },
    },
  });

  // Claude tab starts with its explicit model and effort.
  await expect(hud(page)).toContainText('Claude Code');
  await expect(hud(page)).toContainText('sonnet');
  await expect(hud(page)).toContainText('Effort: high');

  // Live telemetry updates model and context fill, then triggers clear cue at >= 75%.
  await page.evaluate(() =>
    window.backend.telemetry({
      tab: 't-claude',
      model: 'claude-sonnet-5-5',
      effort: null,
      contextUsed: 132_000,
      contextWindow: 200_000,
    }),
  );
  await expect(hud(page)).toContainText('claude-sonnet-5-5');
  await expect(hud(page)).toContainText('132k / 200k (66%)');
  await expect(hud(page).getByRole('status')).toHaveCount(0);

  await page.evaluate(() =>
    window.backend.telemetry({
      tab: 't-claude',
      model: 'claude-sonnet-5-5',
      effort: null,
      contextUsed: 156_000,
      contextWindow: 200_000,
    }),
  );
  await expect(hud(page)).toContainText('156k / 200k (78%)');
  await expect(hud(page).getByRole('status')).toHaveText('Clear recommended');

  // Clicking /compact snippet writes `/compact\r`, and /clear writes `/clear\r`.
  await hud(page).getByRole('button', { name: '/compact' }).click();
  await expect
    .poll(async () => (await calls(page, 'terminal_write')).at(-1))
    .toEqual({ tab: 't-claude', data: '/compact\r' });

  await hud(page).getByRole('button', { name: '/clear' }).click();
  await expect
    .poll(async () => (await calls(page, 'terminal_write')).at(-1))
    .toEqual({ tab: 't-claude', data: '/clear\r' });

  // Codex tab shows its context window and sends `/new\r`.
  await tabRow(page, 't-codex').click();
  await expect(hud(page)).toContainText('Codex');
  await expect(hud(page)).toContainText('gpt-6.2-astra');
  await expect(hud(page)).toContainText('Effort: xhigh');
  await expect(hud(page)).toContainText('112k / 475k (24%)');
  await hud(page).getByRole('button', { name: '/new' }).click();
  await expect
    .poll(async () => (await calls(page, 'terminal_write')).at(-1))
    .toEqual({ tab: 't-codex', data: '/new\r' });

  // Antigravity splits embedded effort from the model name.
  await tabRow(page, 't-agy').click();
  await expect(hud(page)).toContainText('Antigravity');
  await expect(hud(page)).toContainText('gemini-4-neon');
  await expect(hud(page)).toContainText('Effort: medium');
  await expect(hud(page)).toContainText('151k / 1.0M (15%)');

  // Shell tab hides the HUD completely.
  await tabRow(page, 't-shell').click();
  await expect(hud(page)).toHaveCount(0);
});
