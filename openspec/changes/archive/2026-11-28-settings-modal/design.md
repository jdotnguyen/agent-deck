# Design

## Context

See `proposal.md` for motivation. `state.rs` already provides `load::<Settings>` and `atomic_write`, and `sessions.rs` already defines `PageSettings` (which mirrors the frontend `Settings` type).

## Goals / Non-Goals

**Goals:**
- Preserve all non-UI fields in `settings.json` (`root`, `actionsFile`, `flags`, `programs`) when saving from the modal.
- Clamp numeric inputs (`clearAt`: 10..=100, `lowQuota`: 10..=100, `scrollback`: 500..=50_000) and drop blank snippet rows on both client and server.
- Mount `SettingsDialog.svelte` only while open (0% background CPU/RAM).

**Non-Goals:**
- Editing CLI `flags`, custom `programs`, or `actionsFile` paths in the modal (power-user fields stay in `settings.json`).

## Decisions

### 1. `PageSettings` deserialization + `settings_save` command
Add `Deserialize` to `PageSettings` in `src-tauri/src/sessions.rs` (with `#[serde(default)]` fallback via `Settings::default()`), and add `state::update_settings_file(path, scrollback, low_quota, clear_at, snippets)` in `state.rs` that loads existing `Settings`, applies the clamped fields, and calls `atomic_write`. `Sessions` stores `settings` inside `Inner` (behind its existing `Mutex`) so `app_load` after a page reload also returns the updated settings.

### 2. Live frontend application
`Deck.updateSettings(next: Settings)` calls `await backend.saveSettings(next)`, updates `this.settings = saved` and `this.terminals.scrollback = saved.scrollback`, and surfaces any error inline in the dialog if saving fails.

### 3. Entry points
- Gear button (`⚙`) in `Rail.svelte`'s `.head` toolbar.
- `Ctrl+,` shortcut in `App.svelte`.
- `Settings` action in `CommandPalette.svelte`.

## Risks / Trade-offs

- **Updating scrollback on already-open terminals**: `terminals.scrollback` applies to newly created terminals; existing xterm instances can also have `terminal.options.scrollback` updated if desired, or keep it simple by updating `this.terminals.scrollback` (and updating existing views' `terminal.options.scrollback = value` in a 2-line setter on `Terminals`). → Adding `setScrollback(lines)` on `Terminals` makes scrollback live for open tabs too!
