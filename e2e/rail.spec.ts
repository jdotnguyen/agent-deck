// Task 7.2: the rail in the page, against specs/tab-groups.

import { expect, type Page } from '@playwright/test';
import { calls, DECK, FPS, groupBox, open, saved, tabRow, test, threeTabs } from './deck.ts';

const current = (page: Page) => page.locator('[data-tab]:has([aria-current="page"])');

/** The tab whose terminal has the keyboard. */
const typingIn = (page: Page) =>
  page.evaluate(() => document.activeElement?.closest<HTMLElement>('.terminal-view')?.dataset.tab);

const tabsOf = (page: Page, group: string) =>
  groupBox(page, group)
    .locator('[data-tab].slot')
    .evaluateAll((rows) => rows.map((row) => row.getAttribute('data-tab')));

async function menu(page: Page, group: string, item: string) {
  await groupBox(page, group).getByRole('button', { name: `Menu for ${group}` }).click();
  await page.getByRole('menuitem', { name: item }).click();
}

test.beforeEach(async ({ page }) => {
  await open(page, { app: threeTabs() });
});

test('each tab shows its agent, title, repo and status', async ({ page }) => {
  await page.evaluate(() => window.backend.status({ tab: 'two', status: { kind: 'running' } }));
  const one = tabRow(page, 'one');
  await expect(one.getByRole('img', { name: 'Claude Code' })).toBeVisible();
  await expect(one).toContainText('Claude Code');
  await expect(one).toContainText('js-fps');
  await expect(one.getByRole('img', { name: 'starting' })).toBeVisible();
  const two = tabRow(page, 'two');
  await expect(two.getByRole('img', { name: 'Codex' })).toBeVisible();
  await expect(two).toContainText('js-fps');
  await expect(two.getByRole('img', { name: 'running' })).toBeVisible();
  const colour = (id: string) =>
    tabRow(page, id)
      .locator('.icon')
      .evaluate((icon) => getComputedStyle(icon).backgroundColor);
  expect(await colour('one')).not.toBe(await colour('two'));
});

test('a tab that needs the user is marked until the mark is cleared', async ({ page }) => {
  const row = tabRow(page, 'two').locator('.tab');
  await page.evaluate(() =>
    window.backend.status({ tab: 'two', status: { kind: 'finished' }, marked: true }),
  );
  await expect(row).toHaveClass(/marked/);
  await row.locator('.main').click();
  expect((await calls(page, 'tab_opened')).at(-1)).toEqual({ tab: 'two' });
  // The backend then reports it seen.
  await page.evaluate(() => window.backend.status({ tab: 'two', status: { kind: 'finished' } }));
  await expect(row).not.toHaveClass(/marked/);
});

test('create an empty group and name it', async ({ page }) => {
  await page.getByRole('button', { name: 'New group' }).click();
  const name = page.getByRole('textbox', { name: 'Group name' });
  await expect(name).toBeFocused();
  await name.fill('Thalassa review');
  await name.press('Enter');
  await expect(groupBox(page, 'Thalassa review')).toBeVisible();
  expect((await saved(page)).groups.at(-1)).toMatchObject({
    name: 'Thalassa review',
    repo: null,
  });
  expect(await typingIn(page)).toBe('one');

  // Empty, so deleting it asks nothing.
  await menu(page, 'Thalassa review', 'Delete group');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(groupBox(page, 'Thalassa review')).toHaveCount(0);
});

test('rename and recolour a group', async ({ page }) => {
  await menu(page, 'js-fps', 'Rename');
  const name = page.getByRole('textbox', { name: 'Group name' });
  await name.fill('Thalassa');
  await name.press('Enter');

  await groupBox(page, 'Thalassa').locator('.header').click({ button: 'right' });
  await page.getByRole('menuitemradio', { name: 'teal' }).click();
  const toggle = groupBox(page, 'Thalassa').locator('.toggle');
  await expect(toggle).toContainText('Thalassa');
  await expect(toggle).toHaveCSS('color', 'rgb(63, 208, 201)');
  expect((await saved(page)).groups[0]).toMatchObject({
    name: 'Thalassa',
    color: 'teal',
    repo: FPS,
  });
});

test('rename a tab, or leave it as it was', async ({ page }) => {
  await tabRow(page, 'two').locator('.main').dblclick();
  const name = page.getByRole('textbox', { name: 'Tab name' });
  await name.fill('VO casting');
  await name.press('Enter');
  await expect(tabRow(page, 'two')).toContainText('VO casting');
  expect((await saved(page)).tabs.find((tab) => tab.id === 'two')?.title).toBe('VO casting');

  await tabRow(page, 'two').click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Rename' }).click();
  await name.fill('something else');
  await name.press('Escape');
  await expect(tabRow(page, 'two')).toContainText('VO casting');
});

test('drag a tab into another group, where it is dropped', async ({ page }) => {
  // Onto the upper half of `three`: before it.
  await tabRow(page, 'two').dragTo(tabRow(page, 'three'), { targetPosition: { x: 60, y: 4 } });
  await expect.poll(() => tabsOf(page, 'agent-deck')).toEqual(['two', 'three']);
  expect(await tabsOf(page, 'js-fps')).toEqual(['one']);
  const state = await saved(page);
  expect(state.tabs.find((tab) => tab.id === 'two')?.group).toBe('deck');
  // Its program keeps running.
  expect(await calls(page, 'terminal_stop')).toEqual([]);
  expect(await calls(page, 'session_start')).toHaveLength(3);
});

test('drag a tab onto a group header, and within a group', async ({ page }) => {
  await tabRow(page, 'one').dragTo(groupBox(page, 'agent-deck').locator('.toggle'));
  await expect.poll(() => tabsOf(page, 'agent-deck')).toEqual(['three', 'one']);

  const box = (await tabRow(page, 'three').boundingBox())!;
  await tabRow(page, 'one').dragTo(tabRow(page, 'three'), {
    targetPosition: { x: 60, y: 4 },
  });
  await expect.poll(() => tabsOf(page, 'agent-deck')).toEqual(['one', 'three']);
  await tabRow(page, 'one').dragTo(tabRow(page, 'three'), {
    targetPosition: { x: 60, y: box.height - 4 },
  });
  await expect.poll(() => tabsOf(page, 'agent-deck')).toEqual(['three', 'one']);
});

test('drag a tab into a collapsed group', async ({ page }) => {
  await groupBox(page, 'agent-deck').locator('.toggle').click();
  await tabRow(page, 'two').dragTo(groupBox(page, 'agent-deck').locator('.toggle'));
  await expect(groupBox(page, 'agent-deck').locator('.count')).toHaveText('2');
});

test('drag a group above another', async ({ page }) => {
  await groupBox(page, 'agent-deck')
    .locator('.header')
    .dragTo(groupBox(page, 'js-fps').locator('.header'), { targetPosition: { x: 60, y: 4 } });
  await expect
    .poll(async () => (await saved(page))?.groups.map((group) => group.id))
    .toEqual(['deck', 'fps']);
});

test('a collapsed group shows its count and the waiting mark', async ({ page }) => {
  const group = groupBox(page, 'js-fps');
  await group.locator('.toggle').click();
  await expect(group.locator('[data-tab].slot')).toHaveCount(0);
  await expect(group.locator('.count')).toHaveText('2');
  await page.evaluate(() => window.backend.status({ tab: 'one', status: { kind: 'running' } }));
  await expect(group.locator('.header').getByRole('img', { name: 'running' })).toBeVisible();
  await page.evaluate(() => window.backend.status({ tab: 'two', status: { kind: 'waiting' } }));
  await expect(
    group.locator('.header').getByRole('img', { name: 'waiting for you' }),
  ).toBeVisible();
  expect((await saved(page)).groups[0].collapsed).toBe(true);

  await group.locator('.toggle').click();
  await expect(group.locator('[data-tab].slot')).toHaveCount(2);
});

test('deleting a group with tabs asks, then closes them', async ({ page }) => {
  await menu(page, 'js-fps', 'Delete group');
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('2 tabs are closed');
  await expect(dialog.getByRole('button', { name: 'Cancel' })).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  await expect(groupBox(page, 'js-fps')).toBeVisible();
  expect(await calls(page, 'terminal_stop')).toEqual([]);

  await menu(page, 'js-fps', 'Delete group');
  await dialog.getByRole('button', { name: 'Delete group' }).click();
  await expect(groupBox(page, 'js-fps')).toHaveCount(0);
  expect(await calls(page, 'terminal_stop')).toEqual([{ tab: 'one' }, { tab: 'two' }]);
  expect((await saved(page)).tabs.map((tab) => tab.id)).toEqual(['three']);
  await expect(current(page)).toHaveAttribute('data-tab', 'three');
  await expect(page.locator('.terminal-view')).toHaveCount(1);
});

test('closing a running tab asks first', async ({ page }) => {
  await page.getByRole('button', { name: 'Close Codex' }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(tabRow(page, 'two')).toBeVisible();
  await page.getByRole('button', { name: 'Close Codex' }).click();
  await dialog.getByRole('button', { name: 'Close tab' }).click();
  await expect(tabRow(page, 'two')).toHaveCount(0);
  expect(await calls(page, 'terminal_stop')).toEqual([{ tab: 'two' }]);
});

test('Ctrl+Tab and Ctrl+Shift+Tab move through the rail, with the keyboard', async ({ page }) => {
  expect(await typingIn(page)).toBe('one');
  for (const [key, tab] of [
    ['Control+Tab', 'two'],
    ['Control+Tab', 'three'],
    ['Control+Tab', 'one'],
    ['Control+Shift+Tab', 'three'],
  ]) {
    await page.keyboard.press(key);
    await expect(current(page)).toHaveAttribute('data-tab', tab);
    expect(await typingIn(page)).toBe(tab);
    await expect(page.locator('.terminal-view:visible')).toHaveAttribute('data-tab', tab);
  }
  // None of it reached a program.
  expect(await calls(page, 'terminal_write')).toEqual([]);
});

test('Ctrl+Shift+T asks for a new tab', async ({ page }) => {
  await page.keyboard.press('Control+Shift+T');
  const dialog = page.getByRole('dialog', { name: 'New tab' });
  await expect(dialog).toBeVisible();
  // The dialog has the keyboard to itself.
  await page.keyboard.press('Control+Tab');
  await expect(current(page)).toHaveAttribute('data-tab', 'one');
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  expect(await typingIn(page)).toBe('one');
  expect(await calls(page, 'terminal_write')).toEqual([]);
});

test('Ctrl+Shift+W closes the visible tab', async ({ page }) => {
  await page.keyboard.press('Control+Shift+W');
  await page.getByRole('dialog').getByRole('button', { name: 'Close tab' }).click();
  await expect(tabRow(page, 'one')).toHaveCount(0);
  await expect(current(page)).toHaveAttribute('data-tab', 'two');
  expect(await typingIn(page)).toBe('two');
  expect(await calls(page, 'terminal_write')).toEqual([]);
});

test('the rail can be hidden, still showing that a tab waits', async ({ page }) => {
  await page.getByRole('button', { name: 'Hide the tab rail' }).click();
  await expect(tabRow(page, 'one')).toHaveCount(0);
  await page.evaluate(() => window.backend.status({ tab: 'three', status: { kind: 'waiting' } }));
  await expect(page.getByRole('img', { name: 'waiting for you' })).toBeVisible();
  await page.getByRole('button', { name: 'Show the tab rail' }).click();
  await expect(tabRow(page, 'one')).toBeVisible();
});

test('assign, change, and clear a group folder from the group menu', async ({ page }) => {
  const api = 'C:\\repos\\api';
  await open(page, { app: threeTabs(), browse: api });

  // Create an empty group: it has no tooltip and offers "Set folder…".
  await page.getByRole('button', { name: 'New group' }).click();
  const name = page.getByRole('textbox', { name: 'Group name' });
  await name.fill('Backend');
  await name.press('Enter');

  const backendGroup = groupBox(page, 'Backend');
  await expect(backendGroup.locator('.toggle')).not.toHaveAttribute('title');
  await menu(page, 'Backend', 'Set folder…');
  await expect(backendGroup.locator('.toggle')).toHaveAttribute('title', api);
  expect((await saved(page)).groups.find((group) => group.name === 'Backend')?.repo).toBe(api);

  // Change an existing group's folder without closing its tabs.
  await menu(page, 'js-fps', 'Change folder…');
  await expect(groupBox(page, 'js-fps').locator('.toggle')).toHaveAttribute('title', api);
  expect((await saved(page)).groups.find((group) => group.id === 'fps')?.repo).toBe(api);
  expect(await tabsOf(page, 'js-fps')).toEqual(['one', 'two']);
  expect(await calls(page, 'terminal_stop')).toEqual([]);

  // Clear the folder without closing its tabs.
  await menu(page, 'js-fps', 'Clear folder');
  await expect(groupBox(page, 'js-fps').locator('.toggle')).not.toHaveAttribute('title');
  expect((await saved(page)).groups.find((group) => group.id === 'fps')?.repo).toBeNull();
  expect(await tabsOf(page, 'js-fps')).toEqual(['one', 'two']);
  expect(await calls(page, 'terminal_stop')).toEqual([]);
});

test('every group header has a + button that opens the new-tab picker', async ({ page }) => {
  // Foldered group: + opens the picker with that group's folder preselected.
  await groupBox(page, 'agent-deck').getByRole('button', { name: 'New tab in agent-deck' }).click();
  const dialog = page.getByRole('dialog', { name: 'New tab' });
  await expect(dialog).toBeVisible();
  await expect(dialog.getByRole('combobox', { name: 'Project' })).toHaveValue(DECK);
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);

  // Folderless group: + still opens the picker normally.
  await page.getByRole('button', { name: 'New group' }).click();
  const name = page.getByRole('textbox', { name: 'Group name' });
  await name.fill('Scratch');
  await name.press('Enter');
  await groupBox(page, 'Scratch').getByRole('button', { name: 'New tab in Scratch' }).click();
  await expect(dialog).toBeVisible();
});

test('sleep and wake a tab, sleep a group, and close a sleeping tab without confirmation', async ({
  page,
}) => {
  // Sleep tab `two` from its context menu.
  await tabRow(page, 'two').click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Sleep' }).click();
  await expect(tabRow(page, 'two').locator('[data-status="sleeping"]')).toBeVisible();
  expect((await calls(page, 'terminal_stop')).at(-1)).toEqual({ tab: 'two' });
  expect((await saved(page)).tabs.find((tab) => tab.id === 'two')?.sleeping).toBe(true);

  // Clicking sleeping tab `two` wakes and resumes it.
  await tabRow(page, 'two').click();
  await expect.poll(async () => (await calls(page, 'session_start')).length).toBe(4);
  expect((await calls(page, 'session_start')).at(-1)).toMatchObject({
    tab: { id: 'two', sleeping: false },
    fresh: false,
  });

  // Sleep the entire `js-fps` group.
  await menu(page, 'js-fps', 'Sleep group');
  await expect(tabRow(page, 'one').locator('[data-status="sleeping"]')).toBeVisible();
  await expect(tabRow(page, 'two').locator('[data-status="sleeping"]')).toBeVisible();

  // Closing a sleeping tab does not prompt for confirmation.
  await tabRow(page, 'two').getByRole('button', { name: 'Close Codex' }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(tabRow(page, 'two')).toHaveCount(0);
});

test('displays git branch pill on foldered groups and persists alert mute toggle', async ({
  page,
}) => {
  await open(page, {
    app: threeTabs(),
    branches: { [FPS]: 'feat/hud', [DECK]: 'main' },
  });
  await expect(groupBox(page, 'js-fps').locator('.branch')).toHaveText('feat/hud');
  await expect(groupBox(page, 'agent-deck').locator('.branch')).toHaveText('main');

  const mute = page.getByRole('button', { name: 'Mute alerts' });
  await expect(mute).toHaveAttribute('aria-pressed', 'false');
  await mute.click();
  const unmute = page.getByRole('button', { name: 'Unmute alerts' });
  await expect(unmute).toHaveAttribute('aria-pressed', 'true');
  expect(await page.evaluate(() => localStorage.getItem('agent-deck:muted'))).toBe('1');
});

test('Ctrl+Shift+U jumps to urgent tab, pinning protects from Sleep inactive, Ctrl+Shift+D duplicates, and group folder quick actions work', async ({
  page,
  context,
}) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);

  // Waiting tab `three` shows attention badge; Ctrl+Shift+U jumps straight to it.
  await page.evaluate(() =>
    window.backend.status({ tab: 'three', status: { kind: 'waiting' }, marked: true }),
  );
  const badge = page.getByRole('button', { name: /1 tab needs attention/ });
  await expect(badge).toBeVisible();
  await page.keyboard.press('Control+Shift+U');
  await expect(tabRow(page, 'three').locator('.main')).toHaveAttribute('aria-current', 'page');

  // Pin tab `two`: moves to top of `js-fps` and stays awake when Sleep inactive runs.
  await tabRow(page, 'two').click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Pin' }).click();
  await expect(tabRow(page, 'two').locator('.pin')).toBeVisible();
  expect(await tabsOf(page, 'js-fps')).toEqual(['two', 'one']);

  await page.keyboard.press('Control+k');
  await page.getByRole('textbox', { name: /Search tabs/ }).fill('Sleep inactive');
  await page.keyboard.press('Enter');
  await expect(tabRow(page, 'one').locator('[data-status="sleeping"]')).toBeVisible();
  await expect(tabRow(page, 'two').locator('[data-status="sleeping"]')).toHaveCount(0);

  // Duplicate active tab `three` with Ctrl+Shift+D.
  await page.keyboard.press('Control+Shift+D');
  await expect.poll(async () => (await tabsOf(page, 'agent-deck')).length).toBe(2);

  // Group folder quick actions: Open in Explorer & Copy folder path.
  await menu(page, 'js-fps', 'Open in Explorer');
  await expect
    .poll(async () => (await calls(page, 'open_folder')).at(-1))
    .toEqual({ folder: FPS });
  await menu(page, 'js-fps', 'Copy folder path');
  await expect
    .poll(() => page.evaluate(() => navigator.clipboard.readText()))
    .toBe(FPS);
});
