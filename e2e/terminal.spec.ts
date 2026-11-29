// Task 7.3: the terminal view, against specs/terminal-sessions.

import { expect, type Page } from '@playwright/test';
import { calls, open, screen, tab, tabRow, test, threeTabs } from './deck.ts';

declare global {
  interface Window {
    contexts: Set<WebGL2RenderingContext>;
    copied: string;
    /** What the page handed to WebView2, in the drop test. */
    posted: { message: unknown; names: string[] }[];
  }
}

/**
 * The visible terminal's rows. WebGL draws no text into the page, so they are
 * read as the user would: selected with the pointer and copied.
 */
async function text(page: Page): Promise<string> {
  await page.evaluate(() => (window.copied = ''));
  const box = (await screen(page).locator('.xterm-screen').boundingBox())!;
  await page.mouse.move(box.x + 1, box.y + 1);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width - 2, box.y + box.height - 2, { steps: 4 });
  await page.mouse.up();
  await page.keyboard.press('Control+c');
  return page.evaluate(() => window.copied);
}

const print = (page: Page, tab: string, printed: string) =>
  page.evaluate(([id, said]) => window.backend.print(id, said), [tab, printed]);

const show = (page: Page, tab: string) => tabRow(page, tab).locator('.main').click();

const sizes = async (page: Page, command: string) =>
  (await calls(page, command)) as { tab: string; size: { cols: number; rows: number } }[];

/** The WebGL contexts not given up, and the tabs they draw. */
const drawing = (page: Page) =>
  page.evaluate(() =>
    [...window.contexts]
      .filter((context) => !context.isContextLost())
      .map(
        (context) =>
          (context.canvas as HTMLCanvasElement).closest<HTMLElement>('.terminal-view')?.dataset.tab,
      ),
  );

test.beforeEach(async ({ page }) => {
  await page.addInitScript(() => {
    window.contexts = new Set();
    const get = HTMLCanvasElement.prototype.getContext;
    HTMLCanvasElement.prototype.getContext = function (this: HTMLCanvasElement, ...args) {
      const context = get.apply(this, args as Parameters<typeof get>);
      if (context instanceof WebGL2RenderingContext) window.contexts.add(context);
      return context;
    } as typeof get;
    // What a copy would put on the clipboard.
    document.addEventListener('copy', (event) => {
      window.copied = event.clipboardData?.getData('text/plain') ?? '';
    });
  });
});

test('switching tabs shows what a hidden tab printed', async ({ page }) => {
  await open(page, { app: threeTabs() });
  await print(page, 'one', 'first in one\r\n');
  // `two` and `three` have never been shown.
  await print(page, 'two', 'hidden in two\r\n');
  await print(page, 'three', 'hidden in three\r\n');
  expect(await text(page)).toContain('first in one');

  await show(page, 'two');
  await expect(screen(page)).toHaveAttribute('data-tab', 'two');
  expect(await text(page)).toContain('hidden in two');
  expect(await text(page)).not.toContain('first in one');

  await print(page, 'one', 'printed while away\r\n');
  await show(page, 'three');
  expect(await text(page)).toContain('hidden in three');
  await show(page, 'one');
  const one = await text(page);
  expect(one).toContain('first in one');
  expect(one).toContain('printed while away');
});

test('only the visible tab has a WebGL context', async ({ page }) => {
  await open(page, { app: threeTabs() });
  await expect.poll(() => drawing(page)).toEqual(['one']);
  // More switches than a page may hold contexts.
  for (let round = 0; round < 8; round++) {
    for (const tab of ['two', 'three', 'one']) {
      await show(page, tab);
      expect(await drawing(page)).toEqual([tab]);
    }
  }

  await tabRow(page, 'one').getByRole('button', { name: 'Close Claude Code' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Close tab' }).click();
  await expect.poll(() => drawing(page)).toEqual(['two']);
});

test('a session starts at the size of the pane', async ({ page }) => {
  await open(page, { app: threeTabs() });
  const starts = await sizes(page, 'session_start');
  expect(starts[0].size.cols).toBeGreaterThan(80);
  expect(starts[0].size.rows).toBeGreaterThan(24);
  // Hidden tabs too, so their output is laid out for the pane.
  expect(starts.map((start) => start.size)).toEqual(Array(3).fill(starts[0].size));
  expect(await calls(page, 'terminal_resize')).toEqual([]);
});

test('the visible tab is told of a new size, a hidden one when shown', async ({ page }) => {
  await open(page, { app: threeTabs() });
  const [{ size: before }] = await sizes(page, 'session_start');

  await page.setViewportSize({ width: 900, height: 600 });
  await expect.poll(async () => (await sizes(page, 'terminal_resize')).at(-1)).toBeDefined();
  await page.waitForTimeout(200);
  const resized = await sizes(page, 'terminal_resize');
  expect(new Set(resized.map((call) => call.tab))).toEqual(new Set(['one']));
  const after = resized.at(-1)!.size;
  expect(after.cols).toBeLessThan(before.cols);
  expect(after.rows).toBeLessThan(before.rows);

  await show(page, 'two');
  await expect
    .poll(async () => (await sizes(page, 'terminal_resize')).at(-1))
    .toEqual({ tab: 'two', size: after });
});

test('a pane with no area changes no size', async ({ page }) => {
  await open(page, { app: threeTabs() });
  const stage = (display: string) =>
    page.locator('.stage').evaluate((element, value) => (element.style.display = value), display);
  await stage('none');
  await page.waitForTimeout(200);
  await stage('');
  await page.waitForTimeout(200);
  expect(await calls(page, 'terminal_resize')).toEqual([]);
});

test('hiding the rail widens the terminal', async ({ page }) => {
  await open(page, { app: threeTabs() });
  const [{ size: before }] = await sizes(page, 'session_start');
  await page.getByRole('button', { name: 'Hide the tab rail' }).click();
  await expect
    .poll(async () => (await sizes(page, 'terminal_resize')).at(-1)?.size.cols ?? 0)
    .toBeGreaterThan(before.cols);
});

test('the scrollback setting bounds what a tab keeps', async ({ page }) => {
  const app = threeTabs();
  app.settings.scrollback = 20;
  await open(page, { app });
  const rows = (await sizes(page, 'session_start'))[0].size.rows;
  const lines = Array.from({ length: 500 }, (_, index) => `line ${index + 1}.`);
  await print(page, 'one', lines.join('\r\n'));
  await expect.poll(() => text(page)).toContain('line 500.');

  // Far past the top of what is kept.
  for (let up = 0; up < 5; up++) await page.keyboard.press('Shift+PageUp');
  const oldest = 500 - rows - 20 + 1;
  await expect.poll(() => text(page)).toContain(`line ${oldest}.`);
  expect(await text(page)).not.toContain(`line ${oldest - 1}.`);
});

test('typing, Ctrl+C, copying and pasting reach the program as in a console', async ({
  page,
  context,
}) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await open(page, { app: threeTabs() });
  const typed = async () =>
    (await calls(page, 'terminal_write')).map((call) => [call.tab, call.data]);

  await page.keyboard.type('hi');
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('Control+c');
  await expect.poll(typed).toEqual([
    ['one', 'h'],
    ['one', 'i'],
    ['one', '\x1b[A'],
    ['one', '\x03'],
  ]);

  await page.evaluate(() => navigator.clipboard.writeText('pasted text'));
  await page.keyboard.press('Control+v');
  await expect.poll(async () => (await typed()).at(-1)).toEqual(['one', 'pasted text']);
  const count = (await typed()).length;

  // With a selection, Ctrl+C copies it and sends nothing.
  await print(page, 'one', 'copy me\r\n');
  await expect.poll(() => text(page)).toContain('copy me');
  expect(await typed()).toHaveLength(count);
  // The selection is gone, so the next one interrupts.
  await page.keyboard.press('Control+c');
  await expect.poll(async () => (await typed()).at(-1)).toEqual(['one', '\x03']);
});

test('Ctrl+F searches scrollback, Ctrl+=/0 zooms font size, and Copy output copies buffer', async ({
  page,
  context,
}) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await open(page, { app: threeTabs() });
  await print(page, 'one', 'error: missing token\r\nbuild succeeded\r\n');
  await expect.poll(() => text(page)).toContain('build succeeded');

  // Ctrl+F opens search bar, finds matching text, and Escape closes it.
  await page.keyboard.press('Control+f');
  const find = page.getByRole('textbox', { name: 'Find text' });
  await expect(find).toBeFocused();
  await find.fill('missing token');
  await expect(find).not.toHaveClass(/miss/);
  await find.fill('definitely-not-here');
  await expect(find).toHaveClass(/miss/);
  await page.keyboard.press('Escape');
  await expect(find).toHaveCount(0);

  // Ctrl+= zooms in (14 -> 15) and Ctrl+0 resets to 14.
  await page.keyboard.press('Control+=');
  await expect
    .poll(async () => (await calls(page, 'settings_save')).at(-1))
    .toMatchObject({ settings: { fontSize: 15 } });
  await page.keyboard.press('Control+0');
  await expect
    .poll(async () => (await calls(page, 'settings_save')).at(-1))
    .toMatchObject({ settings: { fontSize: 14 } });

  // Copy output from tab context menu copies the buffer to clipboard.
  await tabRow(page, 'one').click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Copy output' }).click();
  await expect
    .poll(() => page.evaluate(() => navigator.clipboard.readText()))
    .toContain('build succeeded');
});

/** Everything typed into `tab`, in order. */
const typed = async (page: Page, id: string) =>
  ((await calls(page, 'terminal_write')) as { tab: string; data: string }[])
    .filter((call) => call.tab === id)
    .map((call) => call.data)
    .join('');

test('Shift+Enter starts a new line in agent tabs, and Enter still sends', async ({ page }) => {
  const app = threeTabs();
  app.state.tabs.push(tab('four', 'fps', 'shell', 'Shell'));
  app.starts.push('four');
  await open(page, { app });

  for (const id of ['one', 'two']) {
    await show(page, id);
    await screen(page).click();
    await page.keyboard.type('first');
    await page.keyboard.press('Shift+Enter');
    await page.keyboard.type('second');
    await page.keyboard.press('Enter');
    // Esc then CR, which the agents read as a new line, and no `\r` beside it.
    await expect.poll(() => typed(page, id)).toBe('first\x1b\rsecond\r');
  }

  // A shell gets what xterm sends for it, as before.
  await show(page, 'four');
  await screen(page).click();
  await page.keyboard.press('Shift+Enter');
  await expect.poll(() => typed(page, 'four')).toBe('\r');
});
/** Drops a file named `name` on `element`, as Explorer would. Returns whether the page cancelled the drag, so the file cannot replace the app. */
const dropFile = (element: ReturnType<Page['locator']>, name: string) =>
  element.evaluate((target, file) => {
    const data = new DataTransfer();
    data.items.add(new File(['x'], file));
    const over = new DragEvent('dragover', { bubbles: true, cancelable: true, dataTransfer: data });
    target.dispatchEvent(over);
    target.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: data }));
    return over.defaultPrevented;
  }, name);

test('files dropped on the terminal have their paths typed in', async ({ page }) => {
  await open(page, { app: threeTabs() });
  await show(page, 'one');
  // The page's half of WebView2, which hands dropped files to the host.
  await page.evaluate(() => {
    window.posted = [];
    const chrome = ((window as { chrome?: object }).chrome ??= {});
    Object.assign(chrome, {
      webview: {
        postMessageWithAdditionalObjects: (message: unknown, files: ArrayLike<File>) =>
          window.posted.push({ message, names: Array.from(files, (file) => file.name) }),
      },
    });
  });

  // Over the terminal, the drop is taken and handed on for the visible tab.
  expect(await dropFile(screen(page), 'shot.png')).toBe(true);
  expect(await page.evaluate(() => window.posted)).toEqual([
    { message: '{"agentDeckDrop":"one"}', names: ['shot.png'] },
  ]);

  // Over the rail, nothing is handed on, and the page still keeps the file out.
  expect(await dropFile(tabRow(page, 'two'), 'shot.png')).toBe(true);
  expect(await page.evaluate(() => window.posted)).toHaveLength(1);

  // The backend's paths are typed in, quoted where they have a space.
  await page.evaluate(() =>
    window.backend.filesDropped('one', ['C:\\My Files\\shot.png', 'C:\\work\\notes.md']),
  );
  await expect.poll(() => typed(page, 'one')).toBe('"C:\\My Files\\shot.png" C:\\work\\notes.md');
});