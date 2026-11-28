// Tasks 8.1 and 8.2: the new-tab picker, against specs/new-tab-launcher. Its
// two app-launch scenarios are in boot.spec.ts.

import { expect, type Page } from '@playwright/test';
import type { AgentOptions, Limit } from '../src/lib/types.ts';
import { calls, DECK, FPS, groupBox, open, saved, tabRow, test, threeTabs } from './deck.ts';
import type { Scenario } from './harness.ts';

const ROOT = 'C:\\repos';
const CLAUDE_EFFORTS = ['low', 'medium', 'high', 'xhigh', 'max'];

const OPTIONS: AgentOptions[] = [
  {
    agent: 'claude',
    installed: true,
    models: {
      defaultModel: 'opus',
      defaultEfforts: CLAUDE_EFFORTS,
      models: ['opus', 'sonnet'].map((id) => ({ id, name: id, efforts: CLAUDE_EFFORTS })),
    },
  },
  {
    agent: 'codex',
    installed: true,
    models: {
      defaultModel: null,
      defaultEfforts: [],
      models: [
        { id: 'gpt-small', name: 'gpt-small', efforts: ['low', 'medium'] },
        { id: 'gpt-large', name: 'gpt-large', efforts: ['medium', 'high', 'xhigh'] },
      ],
    },
  },
  {
    agent: 'antigravity',
    installed: false,
    models: { defaultModel: null, defaultEfforts: [], models: [] },
  },
];

/** Three tabs, `one` (Claude, js-fps) visible, with Codex the suggestion. */
function scenario(more: Partial<Scenario> = {}): Scenario {
  const suggestion = { low: [], alternative: null, best: 'codex' as const };
  return {
    app: threeTabs(),
    options: OPTIONS,
    advice: { claude: suggestion, codex: suggestion },
    ...more,
  };
}

const dialog = (page: Page) => page.getByRole('dialog', { name: 'New tab' });
const agent = (page: Page, name: string) => dialog(page).getByRole('radio', { name });
const repo = (page: Page) => dialog(page).getByRole('combobox', { name: 'Project' });
const groupSelect = (page: Page) => dialog(page).getByRole('combobox', { name: 'Group' });
const model = (page: Page) => dialog(page).getByRole('combobox', { name: 'Model' });
const effort = (page: Page) => dialog(page).getByRole('combobox', { name: 'Effort' });
const resume = (page: Page) => dialog(page).getByRole('radio', { name: /Resume last conversation/ });
const startButton = (page: Page) => dialog(page).getByRole('button', { name: /^Start/ });

const choices = (page: Page, select: ReturnType<typeof model>) =>
  select.locator('option').evaluateAll((all) => all.map((option) => option.textContent?.trim()));

/** Opens the picker and waits until it has the agents and a choice. */
async function picker(page: Page) {
  await page.keyboard.press('Control+Shift+T');
  await expect(dialog(page).locator('input[name="agent"]:checked')).toHaveCount(1);
}

/** The sessions started after the three restored ones. */
const started = async (page: Page) => (await calls(page, 'session_start')).slice(3);

/** Waits for one new session, and says what it was started with. */
async function newSession(page: Page) {
  await expect.poll(async () => (await started(page)).length).toBe(1);
  await expect(dialog(page)).toHaveCount(0);
  const [session] = await started(page);
  return session as { tab: Record<string, unknown>; fresh: boolean; resume: string | null };
}

test('the new-tab button opens the picker, and it asks for fresh limits', async ({ page }) => {
  await open(page, scenario());
  await expect(dialog(page)).toHaveCount(0);
  await page.getByRole('button', { name: '+ New tab' }).click();
  await expect(dialog(page)).toBeVisible();
  await expect.poll(async () => (await calls(page, 'usage_picker_opened')).length).toBe(1);
  await dialog(page).getByRole('button', { name: 'Cancel' }).press('Enter');
  await expect(dialog(page)).toHaveCount(0);
  expect(await started(page)).toEqual([]);
});

test('a missing CLI is greyed out, and the suggestion is marked', async ({ page }) => {
  await open(page, scenario());
  await picker(page);
  await expect(agent(page, 'Antigravity')).toBeDisabled();
  await expect(dialog(page).locator('label.missing')).toContainText('Antigravity');
  await expect(dialog(page).locator('label.missing')).toContainText('not installed');
  await expect(agent(page, 'Claude Code')).toBeEnabled();
  await expect(agent(page, 'Codex suggested')).toBeChecked();
});

test('recent projects are listed in recency order without scanning the root, and opening a tab bumps recency', async ({
  page,
}) => {
  await open(page, scenario());
  await picker(page);
  expect(await choices(page, repo(page))).toEqual(['js-fps', 'agent-deck']);
  expect(await calls(page, 'list_repos')).toEqual([]);

  await repo(page).selectOption(DECK);
  await startButton(page).click();
  await newSession(page);
  expect((await saved(page)).recentFolders).toEqual([DECK, FPS]);

  await picker(page);
  expect(await choices(page, repo(page))).toEqual(['agent-deck', 'js-fps']);
});

test('with no recent projects yet, Start stays disabled until Browse picks a folder', async ({
  page,
}) => {
  const picked = 'D:\\projects\\brand-new';
  await open(
    page,
    scenario({
      app: {
        state: { groups: [], tabs: [], activeTab: null, recentFolders: [] },
        starts: [],
        settings: { scrollback: 5_000, lowQuota: 90 },
      },
      browse: picked,
    }),
  );
  await page.getByRole('button', { name: '+ New tab' }).click();
  await expect(dialog(page).locator('input[name="agent"]:checked')).toHaveCount(1);
  expect(await choices(page, repo(page))).toEqual(['No recent projects — use Browse…']);
  await expect(startButton(page)).toBeDisabled();

  await dialog(page).getByRole('button', { name: 'Browse…' }).click();
  await expect(repo(page)).toHaveValue(picked);
  await expect(startButton(page)).toBeEnabled();
  await startButton(page).click();
  await expect.poll(async () => (await calls(page, 'session_start')).length).toBe(1);
  expect((await saved(page)).recentFolders).toEqual([picked]);
});

test('duplicate recent folder names are disambiguated with their full paths', async ({ page }) => {
  const app = threeTabs();
  app.state.recentFolders = ['C:\\work\\app', 'C:\\personal\\app', DECK];
  await open(page, scenario({ app }));
  await picker(page);
  expect(await choices(page, repo(page))).toEqual([
    'app — C:\\work\\app',
    'app — C:\\personal\\app',
    'agent-deck',
    'js-fps',
  ]);
});

test("the picker preselects the repo of the group it opens from", async ({ page }) => {
  await open(page, scenario());
  // The visible tab is in js-fps.
  await picker(page);
  await expect(repo(page)).toHaveValue(FPS);
  await page.keyboard.press('Escape');

  await groupBox(page, 'agent-deck').getByRole('button', { name: 'Menu for agent-deck' }).click();
  await page.getByRole('menuitem', { name: 'New tab' }).click();
  await expect(repo(page)).toHaveValue(DECK);
});

test('a group created empty opens the picker targeting it without setting its folder', async ({
  page,
}) => {
  await open(page, scenario());
  await page.getByRole('button', { name: 'New group' }).click();
  const name = page.getByRole('textbox', { name: 'Group name' });
  await name.fill('Scratch');
  await name.press('Enter');

  // Menu includes New tab, and + opens the picker targeting Scratch.
  await groupBox(page, 'Scratch').getByRole('button', { name: 'Menu for Scratch' }).click();
  await expect(page.getByRole('menuitem', { name: 'New tab' })).toBeVisible();
  await page.keyboard.press('Escape');

  await groupBox(page, 'Scratch').getByRole('button', { name: 'New tab in Scratch' }).click();
  await expect(dialog(page).locator('input[name="agent"]:checked')).toHaveCount(1);
  const scratchId = (await saved(page)).groups.find((group) => group.name === 'Scratch')!.id;
  await expect(groupSelect(page)).toHaveValue(scratchId);
  await repo(page).selectOption(DECK);
  await startButton(page).click();

  const session = await newSession(page);
  expect(session.tab).toMatchObject({ folder: DECK, group: scratchId });
  const state = await saved(page);
  expect(state.groups.find((group) => group.id === scratchId)?.repo).toBeNull();
});

test('group + defaults to that group, and user can override to another group', async ({ page }) => {
  const custom = 'D:\\custom\\backend';
  const app = threeTabs();
  app.state.groups.push({ id: 'custom', name: 'Backend', color: null, collapsed: false, repo: custom });
  await open(page, scenario({ app }));

  // Opened from top + New tab defaults to automatic grouping.
  await page.getByRole('button', { name: '+ New tab' }).click();
  await expect(dialog(page).locator('input[name="agent"]:checked')).toHaveCount(1);
  await expect(groupSelect(page)).toHaveValue('');
  await repo(page).selectOption(DECK);
  await startButton(page).click();
  expect((await newSession(page)).tab).toMatchObject({ folder: DECK, group: 'deck' });

  // Opened from Backend + preselects Backend and its custom folder outside repos.
  await groupBox(page, 'Backend').getByRole('button', { name: 'New tab in Backend' }).click();
  await expect(dialog(page).locator('input[name="agent"]:checked')).toHaveCount(1);
  await expect(groupSelect(page)).toHaveValue('custom');
  await expect(repo(page)).toHaveValue(custom);

  // Override target group to js-fps: folder syncs to FPS, and new tab lands in js-fps.
  await groupSelect(page).selectOption('fps');
  await expect(repo(page)).toHaveValue(FPS);
  await repo(page).selectOption(DECK);
  await startButton(page).click();
  await expect.poll(async () => (await started(page)).length).toBe(2);
  const second = (await started(page))[1] as { tab: Record<string, unknown> };
  expect(second.tab).toMatchObject({ folder: DECK, group: 'fps' });
});

test('browse to another folder and start there, in a group of its own', async ({ page }) => {
  const other = 'D:\\work\\other';
  await open(page, scenario({ browse: other }));
  await picker(page);
  await dialog(page).getByRole('button', { name: 'Browse…' }).click();
  await expect(repo(page)).toHaveValue(other);
  expect((await calls(page, 'plugin:dialog|open'))[0]).toMatchObject({
    options: { directory: true, defaultPath: FPS },
  });
  await startButton(page).click();
  expect((await newSession(page)).tab).toMatchObject({ folder: other });
  await expect(groupBox(page, 'other')).toBeVisible();
});

test('cancelling the folder dialog keeps the repo', async ({ page }) => {
  await open(page, scenario());
  await picker(page);
  await dialog(page).getByRole('button', { name: 'Browse…' }).click();
  await expect.poll(async () => (await calls(page, 'plugin:dialog|open')).length).toBe(1);
  await expect(repo(page)).toHaveValue(FPS);
});

test("the CLI's default comes first, and Codex efforts follow the model", async ({ page }) => {
  await open(page, scenario());
  await picker(page);
  expect(await choices(page, model(page))).toEqual(["CLI's default", 'gpt-small', 'gpt-large']);
  await model(page).selectOption('gpt-small');
  expect(await choices(page, effort(page))).toEqual(["CLI's default", 'low', 'medium']);
  await effort(page).selectOption('low');

  // The new model takes no "low", so the effort goes back to the default.
  await model(page).selectOption('gpt-large');
  expect(await choices(page, effort(page))).toEqual(["CLI's default", 'medium', 'high', 'xhigh']);
  await expect(effort(page)).toHaveValue('');

  await agent(page, 'Claude Code').check();
  expect((await choices(page, model(page)))[0]).toBe("CLI's default (opus)");
  await model(page).selectOption('sonnet');
  await effort(page).selectOption('max');
  await startButton(page).click();
  expect((await newSession(page)).tab).toMatchObject({
    agent: 'claude',
    model: 'sonnet',
    effort: 'max',
    title: 'Claude Code',
  });
});

test('Antigravity offers its models and no effort', async ({ page }) => {
  const options = structuredClone(OPTIONS);
  options[2] = {
    agent: 'antigravity',
    installed: true,
    models: {
      defaultModel: null,
      defaultEfforts: [],
      models: [{ id: 'gemini-pro', name: 'Gemini Pro (High)', efforts: [] }],
    },
  };
  await open(page, scenario({ options }));
  await picker(page);
  await agent(page, 'Antigravity').check();
  expect(await choices(page, model(page))).toEqual(["CLI's default", 'Gemini Pro (High)']);
  await expect(effort(page)).toHaveCount(0);
});

test('an earlier conversation can be resumed, and says when it was used', async ({ page }) => {
  const lastUsed = Math.floor(Date.now() / 1000) - 7200;
  await open(
    page,
    scenario({ conversations: { [`claude ${FPS}`]: { id: 'earlier-1', lastUsed } } }),
  );
  await picker(page);
  // Codex has none here.
  await expect(dialog(page).getByRole('radio', { name: 'New conversation' })).toBeChecked();
  await expect(resume(page)).toHaveCount(0);

  await agent(page, 'Claude Code').check();
  await expect(resume(page)).toHaveAccessibleName(/used 2h 00m ago/);
  // A new conversation unless asked.
  await expect(resume(page)).not.toBeChecked();
  await resume(page).check();

  // Another repo has no conversation, and coming back asks afresh.
  await repo(page).selectOption(DECK);
  await expect(resume(page)).toHaveCount(0);
  await repo(page).selectOption(FPS);
  await resume(page).check();
  await startButton(page).click();

  const session = await newSession(page);
  expect(session).toMatchObject({ fresh: false, resume: 'earlier-1' });
  expect(session.tab).toMatchObject({ agent: 'claude', folder: FPS, model: null, effort: null });
});

test('a resume that fails to start is tried again with the same conversation', async ({ page }) => {
  const app = threeTabs();
  app.starts = [];
  await open(
    page,
    scenario({
      app,
      conversations: { [`codex ${FPS}`]: { id: 'earlier-2', lastUsed: 0 } },
      failing: { session_start: 'codex did not start' },
    }),
  );
  // Nothing starts, so wait for the page itself.
  await expect(tabRow(page, 'one')).toBeVisible();
  await picker(page);
  await expect(resume(page)).toHaveAccessibleName(/last use unknown/);
  await resume(page).check();
  await startButton(page).click();
  await expect(page.locator('.banner')).toContainText('codex did not start');
  await page.locator('.banner').getByRole('button', { name: 'Start again' }).click();
  await expect.poll(async () => (await calls(page, 'session_start')).length).toBe(2);
  for (const call of await calls(page, 'session_start')) {
    expect(call).toMatchObject({ fresh: false, resume: 'earlier-2' });
  }
});

test('a project action opens a shell tab running it', async ({ page }) => {
  await open(
    page,
    scenario({
      actions: {
        [FPS]: [
          { name: 'Dev server', run: 'call npm run dev' },
          { name: 'Preview', run: 'call npm run preview' },
        ],
      },
    }),
  );
  await picker(page);
  await dialog(page).getByRole('button', { name: 'Dev server' }).press('Enter');
  const session = await newSession(page);
  expect(session).toMatchObject({ fresh: true, resume: null });
  expect(session.tab).toMatchObject({
    agent: 'shell',
    folder: FPS,
    group: 'fps',
    title: 'Dev server',
    command: 'call npm run dev',
    model: null,
    effort: null,
  });
  expect((await saved(page)).tabs.at(-1)).toEqual(session.tab);
  await expect(page.locator('.terminal-view:visible')).toHaveAttribute(
    'data-tab',
    session.tab.id as string,
  );
});

test('actions belong to their repo, and a broken actions file says so', async ({ page }) => {
  const app = threeTabs();
  app.state.recentFolders = [FPS, DECK, ROOT];
  await open(
    page,
    scenario({
      app,
      actions: {
        [FPS]: [{ name: 'Dev server', run: 'call npm run dev' }],
        [ROOT]: 'ai-launcher.actions.json: expected value',
      },
    }),
  );
  await picker(page);
  const action = dialog(page).getByRole('button', { name: 'Dev server' });
  await expect(action).toBeVisible();
  await repo(page).selectOption(DECK);
  await expect(action).toHaveCount(0);
  await repo(page).selectOption(ROOT);
  await expect(dialog(page).getByRole('alert')).toContainText('expected value');
});

test('Enter straight away starts the suggested agent with the defaults', async ({ page }) => {
  await open(page, scenario({ held: ['agent_options'] }));
  await page.keyboard.press('Control+Shift+T');
  // Before the picker has its answers.
  await page.keyboard.press('Enter');
  expect(await started(page)).toEqual([]);
  await page.evaluate(() => window.backend.release('agent_options'));

  const session = await newSession(page);
  expect(session).toMatchObject({ fresh: true, resume: null });
  expect(session.tab).toMatchObject({
    agent: 'codex',
    folder: FPS,
    group: 'fps',
    title: 'Codex',
    model: null,
    effort: null,
    command: null,
  });
  // The new tab has the keyboard.
  await expect
    .poll(() =>
      page.evaluate(
        () => document.activeElement?.closest<HTMLElement>('.terminal-view')?.dataset.tab,
      ),
    )
    .toBe(session.tab.id);
});

test('every choice is reachable with the keyboard', async ({ page }) => {
  await open(
    page,
    scenario({ conversations: { [`claude ${DECK}`]: { id: 'earlier-3', lastUsed: 0 } } }),
  );
  await picker(page);
  await expect(agent(page, 'Codex suggested')).toBeFocused();
  await page.keyboard.press('ArrowUp');
  await expect(agent(page, 'Claude Code')).toBeChecked();
  await page.keyboard.press('Tab');
  await expect(repo(page)).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(repo(page)).toHaveValue(DECK);
  await page.keyboard.press('Tab');
  await expect(dialog(page).getByRole('button', { name: 'Browse…' })).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(groupSelect(page)).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(model(page)).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Tab');
  await expect(effort(page)).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(resume(page)).toBeVisible();
  await page.keyboard.press('Tab');
  await page.keyboard.press('ArrowDown');
  await expect(resume(page)).toBeChecked();
  await page.keyboard.press('Enter');

  const session = await newSession(page);
  expect(session).toMatchObject({ resume: 'earlier-3' });
  expect(session.tab).toMatchObject({
    agent: 'claude',
    folder: DECK,
    model: 'opus',
    effort: 'low',
  });
});

// ---------------------------------------------------------------- low quota

const weekAt = (used: number): Limit => ({
  group: '',
  label: 'Week',
  used,
  reset: Math.floor(Date.now() / 1000) + 2 * 86_400 + 3 * 3600 + 60,
  minutes: 10_080,
  note: '',
});

/** Claude Code's week is 94% used; Codex has room. */
function lowClaude(best: 'claude' | 'codex' = 'codex'): Scenario {
  return scenario({
    advice: {
      claude: { low: [weekAt(94)], alternative: 'codex', best },
      codex: { low: [], alternative: null, best },
    },
  });
}

test('a nearly used-up agent is warned about, and can be started anyway', async ({ page }) => {
  await open(page, lowClaude());
  await picker(page);
  const warning = dialog(page).getByRole('alert');
  await expect(warning).toHaveCount(0);
  await expect(startButton(page)).toHaveText('Start');

  await agent(page, 'Claude Code').check();
  await expect(warning).toContainText('Claude Code is nearly used up.');
  await expect(warning).toContainText('Week: 94% used, resets in 2d 3h');
  await expect(warning).toContainText('Codex has room.');
  await expect(startButton(page)).toHaveText('Start anyway');

  await startButton(page).click();
  expect((await newSession(page)).tab).toMatchObject({ agent: 'claude' });
});

test('the warning offers the agent with room', async ({ page }) => {
  await open(page, lowClaude());
  await picker(page);
  await agent(page, 'Claude Code').check();
  await dialog(page).getByRole('button', { name: 'Use Codex' }).click();
  await expect(agent(page, 'Codex suggested')).toBeChecked();
  await expect(dialog(page).getByRole('alert')).toHaveCount(0);
  await expect(startButton(page)).toHaveText('Start');
});

test('the advice is asked for the chosen model', async ({ page }) => {
  await open(page, lowClaude());
  await picker(page);
  await agent(page, 'Claude Code').check();
  await model(page).selectOption('sonnet');
  await expect
    .poll(async () => (await calls(page, 'usage_advice')).at(-1))
    .toEqual({ agent: 'claude', model: 'sonnet' });
});

test('Enter does not start past a warning that was not shown yet', async ({ page }) => {
  // Claude Code is preselected, being the best of a bad lot.
  await open(page, { ...lowClaude('claude'), held: ['agent_options'] });
  await page.keyboard.press('Control+Shift+T');
  await page.keyboard.press('Enter');
  await page.evaluate(() => window.backend.release('agent_options'));
  await expect(dialog(page).getByRole('alert')).toContainText('94% used');
  expect(await started(page)).toEqual([]);

  await page.keyboard.press('Enter');
  expect((await newSession(page)).tab).toMatchObject({ agent: 'claude' });
});

test('group remembers its preferred agent, model, and effort and preselects them in Picker', async ({
  page,
}) => {
  await open(page, scenario());
  await groupBox(page, 'js-fps').getByRole('button', { name: 'New tab in js-fps' }).click();
  await expect(dialog(page).locator('input[name="agent"]:checked')).toHaveCount(1);
  // Codex is suggested globally, but we pick Claude Code + sonnet + high for js-fps.
  await agent(page, 'Claude Code').check();
  await model(page).selectOption('sonnet');
  await effort(page).selectOption('high');
  await startButton(page).click();
  await newSession(page);

  // Opening + on js-fps again preselects Claude Code, sonnet, high despite Codex being suggested.
  await groupBox(page, 'js-fps').getByRole('button', { name: 'New tab in js-fps' }).click();
  await expect(agent(page, 'Claude Code')).toBeChecked();
  await expect(model(page)).toHaveValue('sonnet');
  await expect(effort(page)).toHaveValue('high');
});
