// Ctrl+K command palette: jump to tab, launch recent project, run actions.

import { expect, type Page } from '@playwright/test';
import { DECK, open, tabRow, test, threeTabs } from './deck.ts';

const palette = (page: Page) => page.getByRole('dialog', { name: 'Command palette' });
const search = (page: Page) => palette(page).getByRole('textbox', { name: /Search tabs/ });

test('Ctrl+K jumps to a tab, runs Sleep inactive tabs, and opens a recent project in Picker', async ({
  page,
}) => {
  await open(page, { app: threeTabs() });

  // Jump to the Review tab (`three`) via Ctrl+K.
  await page.keyboard.press('Control+k');
  await expect(search(page)).toBeFocused();
  await search(page).fill('Review');
  await page.keyboard.press('Enter');
  await expect(palette(page)).toHaveCount(0);
  await expect(tabRow(page, 'three').locator('.main')).toHaveAttribute('aria-current', 'page');

  // Sleep inactive tabs from the palette.
  await page.keyboard.press('Control+k');
  await search(page).fill('Sleep inactive');
  await page.keyboard.press('Enter');
  await expect(tabRow(page, 'one').locator('[data-status="sleeping"]')).toBeVisible();
  await expect(tabRow(page, 'two').locator('[data-status="sleeping"]')).toBeVisible();
  await expect(tabRow(page, 'three').locator('[data-status="sleeping"]')).toHaveCount(0);

  // Open a recent project in the new-tab picker via the palette.
  await page.keyboard.press('Control+k');
  await search(page).fill('Open project: agent-deck');
  await page.keyboard.press('Enter');
  const picker = page.getByRole('dialog', { name: 'New tab' });
  await expect(picker).toBeVisible();
  await expect(picker.getByRole('combobox', { name: 'Project' })).toHaveValue(DECK);
  await page.keyboard.press('Escape');
});
