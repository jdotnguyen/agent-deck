import { describe, expect, test } from 'vitest';
import { filterPalette, type PaletteItem } from './palette.ts';

const item = (id: string, label: string, detail = '', keywords = ''): PaletteItem => ({
  id,
  kind: 'action',
  label,
  detail,
  keywords,
  run() {},
});

describe('Command palette filtering', () => {
  const items = [
    item('1', 'Review', 'agent-deck', 'claude'),
    item('2', 'Sleep inactive tabs', 'Action', 'hibernate'),
    item('3', 'New tab in js-fps', 'Group', 'fps'),
    item('4', 'Claude Code', 'js-fps', 'tab'),
  ];

  test('empty query returns all items in original order', () => {
    expect(filterPalette(items, '  ').map((i) => i.id)).toEqual(['1', '2', '3', '4']);
  });

  test('prefers prefix match over substring over subsequence', () => {
    const list = [
      item('subseq', 'Start New Session', '', ''),
      item('substr', 'My Review Tab', '', ''),
      item('prefix', 'Review', '', ''),
    ];
    expect(filterPalette(list, 'rev').map((i) => i.id)).toEqual(['prefix', 'substr']);
    expect(filterPalette(list, 'sns').map((i) => i.id)).toEqual(['subseq']);
  });

  test('matches detail and keywords case-insensitively', () => {
    expect(filterPalette(items, 'HIBERNATE').map((i) => i.id)).toEqual(['2']);
    expect(filterPalette(items, 'agent-deck').map((i) => i.id)).toEqual(['1']);
  });
});
