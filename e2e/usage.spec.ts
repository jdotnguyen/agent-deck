// Task 7.5: the usage strip, against specs/agent-usage, with mocked limits.

import { expect, type Page } from '@playwright/test';
import type { Agent, AgentView, Limit } from '../src/lib/types.ts';
import { open, test, threeTabs } from './deck.ts';

/** The page's clock, so that ages and resets are exact. */
const NOW = Date.parse('2026-11-27T15:00:00Z') / 1000;

const limit = (
  label: string,
  used: number,
  { group = '', reset = NOW + 7_500 } = {},
): Limit => ({
  group,
  label,
  used,
  reset,
  minutes: label === '5 hour' ? 300 : 10_080,
  note: '',
});

function view(agent: Agent, limits: Limit[], change: Partial<AgentView> = {}): AgentView {
  return {
    agent,
    installed: true,
    fetching: false,
    error: null,
    usage: { fetched: NOW - 60, limits, extra: [] },
    ...change,
  };
}

const USAGE: AgentView[] = [
  view('claude', [limit('5 hour', 17), limit('Week', 94), limit('Week · Fable', 3)]),
  view('codex', [limit('5 hour', 75), limit('Week', 40)], {
    usage: {
      fetched: NOW - 60,
      limits: [limit('5 hour', 75), limit('Week', 40)],
      extra: ['Plan: plus'],
    },
  }),
  view('antigravity', [
    limit('5 hour', 1, { group: 'Gemini' }),
    limit('Week', 26, { group: 'Gemini' }),
    limit('5 hour', 2, { group: 'Claude and GPT' }),
    limit('Week', 47, { group: 'Claude and GPT' }),
  ]),
];

const strip = (page: Page) => page.getByRole('group', { name: 'Usage limits' });
const row = (page: Page, agent: Agent) => strip(page).locator(`.row[data-agent="${agent}"]`);
const meter = (page: Page, name: string) => strip(page).getByRole('meter', { name: `${name} use` });
const details = (page: Page) => page.getByRole('tooltip');

async function openWith(page: Page, usage: AgentView[], defaultModel: string | null = null) {
  await page.clock.install({ time: NOW * 1000 });
  await open(page, {
    app: threeTabs(),
    usage,
    options: [
      {
        agent: 'antigravity',
        installed: true,
        models: { defaultModel, defaultEfforts: [], models: [] },
      },
    ],
  });
}

test('each installed agent shows two bars, coloured by how full they are', async ({ page }) => {
  await openWith(page, USAGE);
  await expect(strip(page).getByRole('meter')).toHaveCount(6);
  await expect(meter(page, 'Claude Code 5 hour')).toHaveAttribute('aria-valuenow', '17');
  await expect(meter(page, 'Claude Code Week')).toHaveAttribute('aria-valuenow', '94');
  await expect(meter(page, 'Claude Code 5 hour').locator('.fill')).toHaveClass(/ok/);
  await expect(meter(page, 'Claude Code Week').locator('.fill')).toHaveClass(/low/);
  await expect(meter(page, 'Codex 5 hour').locator('.fill')).toHaveClass(/filling/);
  // Gemini's pool, which the default model draws on.
  await expect(meter(page, 'Antigravity Week')).toHaveAttribute('aria-valuenow', '26');
  await expect(row(page, 'claude').locator('.age')).toHaveCount(0);

  const [full, part] = await Promise.all(
    [meter(page, 'Claude Code Week'), meter(page, 'Claude Code 5 hour')].map(async (bar) => {
      const whole = (await bar.boundingBox())!.width;
      return (await bar.locator('.fill').boundingBox())!.width / whole;
    }),
  );
  expect(full).toBeCloseTo(0.94, 1);
  expect(part).toBeCloseTo(0.17, 1);
});

test('Antigravity’s bars follow its default model’s pool', async ({ page }) => {
  await openWith(page, USAGE, 'claude-opus-5-5');
  await expect(meter(page, 'Antigravity Week')).toHaveAttribute('aria-valuenow', '47');
});

test('an agent that is not installed is left out', async ({ page }) => {
  await openWith(page, [USAGE[0], view('codex', [], { installed: false, usage: null })]);
  await expect(strip(page).locator('.row')).toHaveCount(1);
});

test('hovering shows every limit, with its reset', async ({ page }) => {
  await openWith(page, USAGE);
  await expect(details(page)).toHaveCount(0);
  await strip(page).hover();
  const claude = details(page).getByRole('region', { name: 'Claude Code' });
  await expect(claude.getByRole('row', { name: /Week · Fable 3% resets in 2h 05m/ })).toBeVisible();
  const antigravity = details(page).getByRole('region', { name: 'Antigravity' });
  await expect(antigravity.getByRole('row')).toHaveCount(4);
  await expect(antigravity.getByRole('row', { name: /Claude and GPT · Week 47%/ })).toBeVisible();
  await expect(antigravity.getByRole('row', { name: /Gemini · 5 hour 1%/ })).toBeVisible();
  await expect(details(page)).toContainText('Plan: plus');
  await expect(claude).toContainText('Fetched 1m ago');
  await page.mouse.move(700, 100);
  await expect(details(page)).toHaveCount(0);
});

test('the keyboard reaches the details too', async ({ page }) => {
  await openWith(page, USAGE);
  await strip(page).focus();
  await expect(details(page)).toBeVisible();
});

test('a stale fetch is shown with its age and why', async ({ page }) => {
  const old = { fetched: NOW - 7_200, limits: [limit('5 hour', 55), limit('Week', 20)], extra: [] };
  await openWith(page, [view('claude', [], { usage: old, error: 'timed out' })]);
  await expect(row(page, 'claude').locator('.age')).toHaveText('2h 00m ago');
  await expect(row(page, 'claude')).toHaveClass(/stale/);
  await expect(meter(page, 'Claude Code 5 hour')).toHaveAttribute('aria-valuenow', '55');
  await strip(page).hover();
  await expect(details(page)).toContainText('Last fetch failed: timed out');
});

test('limits left from an earlier run are marked as they age', async ({ page }) => {
  await openWith(page, [USAGE[0]]);
  await expect(row(page, 'claude').locator('.age')).toHaveCount(0);
  await page.clock.fastForward('11:00');
  await expect(row(page, 'claude').locator('.age')).toHaveText('12m ago');
});

test('an agent with no limits to show is unavailable, with a reason', async ({ page }) => {
  await openWith(page, [
    view('codex', [], { usage: null, error: '/usage was not recognised' }),
    view('claude', [], { usage: null, fetching: true }),
  ]);
  await expect(row(page, 'codex')).toContainText('unavailable');
  await expect(row(page, 'claude')).toContainText('reading limits');
  await strip(page).hover();
  await expect(details(page)).toContainText('Unavailable: /usage was not recognised');
});

test('a limit whose reset has passed shows 0%', async ({ page }) => {
  await openWith(page, [
    view('claude', [
      limit('5 hour', 80, { reset: NOW - 60 }),
      // Passes while the page is open.
      limit('Week', 70, { reset: NOW + 60 }),
    ]),
  ]);
  await expect(meter(page, 'Claude Code 5 hour')).toHaveAttribute('aria-valuenow', '0');
  await expect(meter(page, 'Claude Code Week')).toHaveAttribute('aria-valuenow', '70');
  await page.clock.fastForward('01:15');
  await expect(meter(page, 'Claude Code Week')).toHaveAttribute('aria-valuenow', '0');
  await strip(page).hover();
  await expect(details(page).getByRole('row', { name: /5 hour 0% has reset/ })).toBeVisible();
});

test('new limits replace the old', async ({ page }) => {
  await openWith(page, USAGE);
  await expect(meter(page, 'Claude Code 5 hour')).toHaveAttribute('aria-valuenow', '17');
  await page.evaluate(
    (usage) => window.backend.usage(usage),
    [view('claude', [limit('5 hour', 31), limit('Week', 95)])],
  );
  await expect(meter(page, 'Claude Code 5 hour')).toHaveAttribute('aria-valuenow', '31');
  await expect(strip(page).locator('.row')).toHaveCount(1);
});
