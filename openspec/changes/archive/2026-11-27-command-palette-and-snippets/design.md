# Design

## Context

See `proposal.md` for motivation. `App.svelte` already captures app shortcuts (`Ctrl+Tab`, `Ctrl+Shift+T`, `Ctrl+Shift+W`) before the terminal sees them, and `SessionHud.svelte` already renders the `/clear` button above the terminal pane.

## Goals / Non-Goals

**Goals:**
- Pure, zero-dependency fuzzy filtering in `src/lib/palette.ts` (unit-tested with Vitest).
- Mount `CommandPalette.svelte` only while open (0% background CPU/RAM).
- Reuse `Settings` / `PageSettings` with `#[serde(default)]` for configurable `snippets`.

**Non-Goals:**
- Persistent command history or multi-step palette wizards.
- Per-snippet keyboard shortcuts (can be added later).

## Decisions

### 1. Configurable `Snippet` list in `Settings`
Add `#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)] pub struct Snippet { pub label: String, pub command: String }` and `pub snippets: Vec<Snippet>` to `Settings` (defaulting to `[Snippet { label: "/compact", command: "/compact" }]`). Forward to `PageSettings` and `types.ts` (`Settings.snippets?: Snippet[]`).

### 2. Pure palette filtering in `src/lib/palette.ts`
`filterPalette(items, query)` scores each item against `label`, `detail`, and `keywords`:
- Exact prefix of `label` (score 3) > substring of `label`/`detail`/`keywords` (score 2) > ordered character subsequence (score 1) > no match (excluded).
- Preserves original item order within equal scores.

### 3. `Deck.sendCommand(id, command)` and `Deck.openPicker(group, folder)`
- `sendCommand(id, command)` writes `${command}\r` to `backend.writeTerminal` and refocuses the terminal (used by both `clearTab` and HUD snippets).
- `openPicker(group = null, folder = null)` lets the palette open the picker directly on any recent project path.

## Risks / Trade-offs

- **`Ctrl+K` inside terminal CLIs**: `Ctrl+K` is kill-to-end-of-line in readline; `App.svelte` intercepts it at window capture phase (just like `Ctrl+Shift+T`) so the palette is always reachable. → Documented in the palette's shortcut hint.
