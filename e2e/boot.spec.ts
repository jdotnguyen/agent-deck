// What the app shows as it starts.

import { expect } from '@playwright/test';
import { calls, open, saved, tabRow, test, threeTabs } from './deck.ts';

test('the saved tabs start in the order given, and nothing else asks', async ({ page }) => {
  const app = threeTabs();
  app.state.activeTab = 'three';
  app.starts = ['three', 'one', 'two'];
  await open(page, { app });
  expect((await calls(page, 'session_start')).map((call) => (call.tab as { id: string }).id)).toEqual(
    app.starts,
  );
  expect((await calls(page, 'tab_opened'))[0]).toEqual({ tab: 'three' });
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(tabRow(page, 'two')).toBeVisible();
  // Loading changed nothing, so nothing is saved.
  expect(await calls(page, 'state_save')).toEqual([]);
});

test('each restored session waits for the one before to print, or for 1.5 s', async ({ page }) => {
  const app = threeTabs();
  app.state.activeTab = 'one';
  app.starts = ['one', 'two', 'three'];
  // "one" says nothing, so "two" waits out the time; "two" prints later.
  await page.addInitScript((given) => (window.scenario = given), { app, quiet: ['one', 'two'] });
  await page.goto('/e2e/harness.html');
  const started = async () =>
    (await calls(page, 'session_start')).map((call) => (call.tab as { id: string }).id);
  await expect.poll(started).toEqual(['one']);
  const first = Date.now();
  await expect.poll(started, { timeout: 5_000 }).toEqual(['one', 'two']);
  expect(Date.now() - first).toBeGreaterThan(1_000);
  // Still waiting on "two" until it prints.
  await page.waitForTimeout(300);
  expect(await started()).toEqual(['one', 'two']);
  await page.evaluate(() => window.backend.print('two', 'ready'));
  await expect.poll(started).toEqual(['one', 'two', 'three']);
});

test('with nothing saved, the rail offers a new tab', async ({ page }) => {
  await open(page, {
    app: {
      state: { groups: [], tabs: [], activeTab: null, recentFolders: [] },
      starts: [],
      settings: { scrollback: 5_000, lowQuota: 90 },
    },
  });
  await expect(page.getByText('No tabs open.')).toBeVisible();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await page.getByRole('button', { name: '+ New tab' }).click();
  await expect(page.getByRole('dialog', { name: 'New tab' })).toBeVisible();
});

test('a state that cannot be loaded is never saved over', async ({ page }) => {
  await page.addInitScript(
    (scenario) => (window.scenario = scenario),
    { app: { ...threeTabs(), starts: [] }, failing: { app_load: 'access denied' } },
  );
  await page.goto('/e2e/harness.html');
  await expect(page.getByRole('alert')).toContainText('access denied');
  await page.getByRole('button', { name: 'New group' }).click();
  await page.getByRole('textbox', { name: 'Group name' }).press('Enter');
  await expect(page.getByRole('listitem', { name: 'Group New group' })).toBeVisible();
  expect(await saved(page)).toBeUndefined();
});
