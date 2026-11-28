// Pure fuzzy filtering and scoring for the Ctrl+K command palette.

export type PaletteKind = 'tab' | 'group' | 'project' | 'action';

export interface PaletteItem {
  id: string;
  kind: PaletteKind;
  label: string;
  detail: string;
  keywords: string;
  run(): void;
}

function isSubsequence(needle: string, haystack: string): boolean {
  let i = 0;
  for (let j = 0; j < haystack.length && i < needle.length; j++) {
    if (haystack[j] === needle[i]) i++;
  }
  return i === needle.length;
}

function scoreItem(item: PaletteItem, needle: string): number {
  const label = item.label.toLowerCase();
  if (label.startsWith(needle)) return 3;
  const combined = `${label} ${item.detail.toLowerCase()} ${item.keywords.toLowerCase()}`;
  if (combined.includes(needle)) return 2;
  if (isSubsequence(needle, combined)) return 1;
  return 0;
}

/** Filters and orders palette items by relevance while preserving order within ties. */
export function filterPalette<T extends PaletteItem>(items: readonly T[], query: string): T[] {
  const needle = query.trim().toLowerCase();
  if (!needle) return [...items];
  return items
    .map((item, index) => ({ item, index, score: scoreItem(item, needle) }))
    .filter((entry) => entry.score > 0)
    .sort((a, b) => b.score - a.score || a.index - b.index)
    .map((entry) => entry.item);
}
