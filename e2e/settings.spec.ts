// Settings modal: open via Ctrl+, or rail button, cancel without saving, save live changes.

import { expect, type Page } from '@playwright/test';
import { calls, open, test, threeTabs } from './deck.ts';

const modal = (page: Page) => page.getByRole('dialog', { name: 'Settings' });
const hud = (page: Page) => page.getByRole('region', { name: 'Session status' });

test('opens via Ctrl+, cancels without saving, and saves thresholds & snippets live', async ({
  page,
}) => {
  await open(page, {
    app: threeTabs(),
    telemetry: {
      one: {
        tab: 'one',
        model: 'claude-sonnet-5-5',
        effort: 'high',
        contextUsed: 130_000,
        contextWindow: 200_000, // 65%
      },
    },
  });

  // At default clearAt (75%), 65% does not show Clear recommended.
  await expect(hud(page)).toContainText('130k / 200k (65%)');
  await expect(hud(page).getByRole('status')).toHaveCount(0);

  // Open via Ctrl+,, edit, and Escape to cancel without saving.
  await page.keyboard.press('Control+,');
  await expect(modal(page)).toBeVisible();
  await modal(page).getByLabel('Clear context cue (%)').fill('60');
  await page.keyboard.press('Escape');
  await expect(modal(page)).toHaveCount(0);
  expect(await calls(page, 'settings_save')).toEqual([]);

  // Open via rail Settings button, set clearAt to 60%, fontSize to 16, add /plan snippet, and Save.
  await page.getByRole('button', { name: 'Settings' }).click();
  await expect(modal(page)).toBeVisible();
  await modal(page).getByLabel('Clear context cue (%)').fill('60');
  await modal(page).getByLabel('Terminal font size (px)').fill('16');
  await modal(page).getByRole('button', { name: '+ Add snippet' }).click();
  await modal(page).getByLabel('Snippet label 2').fill('/plan');
  await modal(page).getByLabel('Snippet command 2').fill('/plan');
  await modal(page).getByRole('button', { name: 'Save' }).click();

  await expect(modal(page)).toHaveCount(0);
  expect((await calls(page, 'settings_save')).at(-1)).toEqual({
    settings: {
      scrollback: 5_000,
      fontSize: 16,
      lowQuota: 90,
      clearAt: 60,
      snippets: [
        { label: '/compact', command: '/compact' },
        { label: '/plan', command: '/plan' },
      ],
    },
  });

  // Live effect: 65% now crosses 60% clearAt, and /plan appears in the HUD.
  await expect(hud(page).getByRole('status')).toHaveText('Clear recommended');
  await expect(hud(page).getByRole('button', { name: '/plan' })).toBeVisible();
});
