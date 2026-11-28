// What the tests share: scenarios, and the page's side of the mocked backend.

import { expect, test as base, type Locator, type Page } from '@playwright/test';
import type { Agent, Group, LoadedApp, Tab } from '../src/lib/types.ts';
import type { Call, Scenario } from './harness.ts';

export const FPS = 'C:\\repos\\js-fps';
export const DECK = 'C:\\repos\\agent-deck';

export function group(id: string, name: string, repo: string | null = null): Group {
  return { id, name, color: null, collapsed: false, repo };
}

export function tab(id: string, groupId: string, agent: Agent, title: string, folder = FPS): Tab {
  return { id, group: groupId, agent, folder, title, model: null, effort: null, command: null };
}

/**
 * Two groups: `js-fps` with tabs `one` (Claude, visible) and `two` (Codex), and
 * `agent-deck` with `three`. All three sessions are started.
 */
export function threeTabs(): LoadedApp {
  return {
    state: {
      groups: [group('fps', 'js-fps', FPS), group('deck', 'agent-deck', DECK)],
      tabs: [
        tab('one', 'fps', 'claude', 'Claude Code'),
        tab('two', 'fps', 'codex', 'Codex'),
        tab('three', 'deck', 'claude', 'Review', DECK),
      ],
      activeTab: 'one',
      recentFolders: [FPS, DECK],
    },
    starts: ['one', 'two', 'three'],
    settings: { scrollback: 5_000, lowQuota: 90 },
  };
}

/** Fails a test whose page threw or logged an error. */
export const test = base.extend<{ errors: string[] }>({
  errors: [
    async ({ page }, use) => {
      const errors: string[] = [];
      page.on('pageerror', (error) => errors.push(String(error)));
      page.on('console', (message) => {
        if (message.type() === 'error') errors.push(message.text());
      });
      await use(errors);
      expect(errors).toEqual([]);
    },
    { auto: true },
  ],
});

/** Opens the app on a scenario and waits until its sessions have started. */
export async function open(page: Page, scenario: Scenario): Promise<void> {
  await page.addInitScript((given) => (window.scenario = given), scenario);
  await page.goto('/e2e/harness.html');
  await expect.poll(async () => (await calls(page, 'session_start')).length).toBe(
    scenario.app.starts.length,
  );
}

/** The commands the page sent, all or those of one name. */
export async function calls(page: Page, command?: string): Promise<Call['args'][]> {
  const all: Call[] = await page.evaluate(() => window.backend?.calls ?? []);
  return all.filter((call) => !command || call.command === command).map((call) => call.args);
}

/** The last thing the page saved. */
export async function saved(page: Page): Promise<LoadedApp['state']> {
  const saves = await calls(page, 'state_save');
  return saves.at(-1)?.state as LoadedApp['state'];
}

export const tabRow = (page: Page, id: string): Locator => page.locator(`[data-tab="${id}"].slot`);

export const groupBox = (page: Page, name: string): Locator =>
  page.getByRole('listitem', { name: `Group ${name}`, exact: true });

/** The visible terminal's text. */
export const screen = (page: Page): Locator => page.locator('.terminal-view:visible');
