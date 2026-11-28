// Task 7.4: what a stopped session shows, on mocked exit and resume-failure
// events.

import { expect, type Page } from '@playwright/test';
import type { TerminalEvent } from '../src/lib/types.ts';
import { calls, open, tabRow, test, threeTabs } from './deck.ts';

const banner = (page: Page) => page.locator('.banner');

const tell = (page: Page, tab: string, event: TerminalEvent) =>
  page.evaluate(([id, said]) => window.backend.tell(id, said), [tab, event] as const);

/** What the backend sends when a program exits: both the event and the status. */
async function exit(page: Page, tab: string, code: number) {
  await page.evaluate(
    ([id, code]) =>
      window.backend.status({
        tab: id,
        status: code === 0 ? { kind: 'ended' } : { kind: 'failed', code },
      }),
    [tab, code] as const,
  );
  await tell(page, tab, { kind: 'exited', code, class: code === 0 ? 'endedByUser' : 'failed' });
}

const starts = async (page: Page) =>
  (await calls(page, 'session_start')).map((call) => [
    (call.tab as { id: string }).id,
    call.fresh,
  ]);

const typingIn = (page: Page) =>
  page.evaluate(() => document.activeElement?.closest<HTMLElement>('.terminal-view')?.dataset.tab);

test.beforeEach(async ({ page }) => {
  await open(page, { app: threeTabs() });
});

test('a running session has no banner', async ({ page }) => {
  await page.evaluate(() => window.backend.status({ tab: 'one', status: { kind: 'running' } }));
  await expect(banner(page)).toHaveCount(0);
});

test('an ended session can be started again', async ({ page }) => {
  await exit(page, 'one', 0);
  await expect(banner(page)).toContainText('Session ended.');
  await expect(tabRow(page, 'one').getByRole('img', { name: 'ended' })).toBeVisible();

  await banner(page).getByRole('button', { name: 'Start again' }).click();
  await expect(banner(page)).toHaveCount(0);
  await expect(tabRow(page, 'one').getByRole('img', { name: 'starting' })).toBeVisible();
  expect((await starts(page)).at(-1)).toEqual(['one', false]);
  expect(await typingIn(page)).toBe('one');
});

test('a failed session shows its exit code', async ({ page }) => {
  await exit(page, 'one', 1);
  await expect(banner(page)).toContainText('The program failed with exit code 1.');
  await expect(tabRow(page, 'one').getByRole('img', { name: 'failed' })).toBeVisible();
  await banner(page).getByRole('button', { name: 'Start again' }).click();
  await expect(banner(page)).toHaveCount(0);
  expect((await starts(page)).at(-1)).toEqual(['one', false]);
});

test('the exit event alone is enough', async ({ page }) => {
  await tell(page, 'one', { kind: 'exited', code: 3, class: 'failed' });
  await expect(banner(page)).toContainText('exit code 3');
});

test('a program the app stopped shows nothing', async ({ page }) => {
  await tell(page, 'one', { kind: 'exited', code: 1, class: 'stoppedByApp' });
  await expect(banner(page)).toHaveCount(0);
});

test('each tab has its own banner', async ({ page }) => {
  await exit(page, 'two', 2);
  await expect(banner(page)).toHaveCount(0);
  await tabRow(page, 'two').locator('.main').click();
  await expect(banner(page)).toContainText('exit code 2');
  await tabRow(page, 'one').locator('.main').click();
  await expect(banner(page)).toHaveCount(0);
});

test('closing a stopped tab from its banner asks nothing', async ({ page }) => {
  await exit(page, 'one', 0);
  await banner(page).getByRole('button', { name: 'Close tab' }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(tabRow(page, 'one')).toHaveCount(0);
  expect(await calls(page, 'terminal_stop')).toEqual([{ tab: 'one' }]);
  expect(await typingIn(page)).toBe('two');
});

test('a conversation that is gone can be started fresh', async ({ page }) => {
  await tell(page, 'one', { kind: 'resumeFailed' });
  await expect(banner(page)).toContainText('The saved conversation no longer exists.');
  await expect(tabRow(page, 'one').getByRole('img', { name: 'failed' })).toBeVisible();
  // The exit that follows does not replace the reason.
  await exit(page, 'one', 1);
  await expect(banner(page)).toContainText('The saved conversation no longer exists.');
  await expect(banner(page).getByRole('button', { name: 'Start again' })).toHaveCount(0);

  await banner(page).getByRole('button', { name: 'Start fresh' }).click();
  await expect(banner(page)).toHaveCount(0);
  expect((await starts(page)).at(-1)).toEqual(['one', true]);
});

test('a conversation that is gone can be given up', async ({ page }) => {
  await tell(page, 'one', { kind: 'resumeFailed' });
  await banner(page).getByRole('button', { name: 'Close tab' }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(tabRow(page, 'one')).toHaveCount(0);
});

test('an earlier program says nothing about the new one', async ({ page }) => {
  await exit(page, 'one', 1);
  await banner(page).getByRole('button', { name: 'Start again' }).click();
  await expect(banner(page)).toHaveCount(0);
  // The first session's events arrive late.
  await page.evaluate(() => {
    window.backend.tell('one', { kind: 'exited', code: 9, class: 'failed' }, 0);
    window.backend.tell('one', { kind: 'resumeFailed' }, 0);
  });
  await expect(banner(page)).toHaveCount(0);
});

test('a program that cannot be started says why', async ({ page }) => {
  // From here on the backend cannot start anything.
  await page.evaluate(() => (window.scenario!.failing = { session_start: 'could not start codex' }));
  await exit(page, 'two', 1);
  await tabRow(page, 'two').locator('.main').click();
  await banner(page).getByRole('button', { name: 'Start again' }).click();
  await expect(banner(page)).toContainText('could not start codex');
  await expect(tabRow(page, 'two').getByRole('img', { name: 'failed' })).toBeVisible();
  // A "starting" status sent before the failure changes nothing.
  await page.evaluate(() => window.backend.status({ tab: 'two', status: { kind: 'starting' } }));
  await expect(banner(page)).toContainText('could not start codex');
  await expect(banner(page).getByRole('button', { name: 'Start again' })).toBeVisible();
});
