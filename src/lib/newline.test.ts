import { describe, expect, test } from 'vitest';
import { isShiftEnter, newlineFor } from './newline.ts';

const key = (init: Partial<KeyboardEvent>) =>
  ({ key: 'Enter', shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, ...init }) as KeyboardEvent;

describe('Shift+Enter', () => {
  test('agent tabs get Esc then CR, which the agents read as a new line', () => {
    expect(newlineFor('claude')).toBe('\x1b\r');
    expect(newlineFor('codex')).toBe('\x1b\r');
    expect(newlineFor('antigravity')).toBe('\x1b\r');
  });

  test('shell tabs are left to xterm', () => {
    expect(newlineFor('shell')).toBeNull();
  });

  test('only Shift+Enter with no other modifier counts', () => {
    expect(isShiftEnter(key({ shiftKey: true }))).toBe(true);
    expect(isShiftEnter(key({}))).toBe(false);
    expect(isShiftEnter(key({ shiftKey: true, ctrlKey: true }))).toBe(false);
    expect(isShiftEnter(key({ shiftKey: true, altKey: true }))).toBe(false);
    expect(isShiftEnter(key({ shiftKey: true, metaKey: true }))).toBe(false);
    expect(isShiftEnter(key({ key: 'a', shiftKey: true }))).toBe(false);
  });
});
