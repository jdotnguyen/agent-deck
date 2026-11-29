import { afterEach, describe, expect, it, vi } from 'vitest';
import { DROP_KEY, dropText, sendDroppedFiles } from './dropped.ts';

describe('dropText', () => {
  it('types a plain path as it is', () => {
    expect(dropText(['C:\\work\\shot.png'])).toBe('C:\\work\\shot.png');
  });

  it('quotes a path with a space', () => {
    expect(dropText(['C:\\My Files\\a b.txt'])).toBe('"C:\\My Files\\a b.txt"');
  });

  it('puts several paths one space apart', () => {
    expect(dropText(['C:\\a.txt', 'C:\\x y\\b.txt'])).toBe('C:\\a.txt "C:\\x y\\b.txt"');
  });

  it('types nothing for no paths', () => {
    expect(dropText([])).toBe('');
    expect(dropText([''])).toBe('');
  });
});

describe('sendDroppedFiles', () => {
  afterEach(() => {
    delete (globalThis as { chrome?: unknown }).chrome;
  });

  const file = new File(['x'], 'a.txt');

  it('hands the files to WebView2 with the tab', () => {
    const post = vi.fn();
    (globalThis as { chrome?: unknown }).chrome = { webview: { postMessageWithAdditionalObjects: post } };
    expect(sendDroppedFiles('one', [file])).toBe(true);
    expect(post).toHaveBeenCalledWith(JSON.stringify({ [DROP_KEY]: 'one' }), [file]);
  });

  it('does nothing without WebView2 or files', () => {
    expect(sendDroppedFiles('one', [file])).toBe(false);
    const post = vi.fn();
    (globalThis as { chrome?: unknown }).chrome = { webview: { postMessageWithAdditionalObjects: post } };
    expect(sendDroppedFiles('one', [])).toBe(false);
    expect(post).not.toHaveBeenCalled();
  });
});
