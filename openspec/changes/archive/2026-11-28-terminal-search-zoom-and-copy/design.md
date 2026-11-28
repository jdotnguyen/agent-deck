# Design

## Context

See `proposal.md` for motivation. `Terminals` (`src/lib/terminals.ts`) already owns each tab's `Terminal` instance and `FitAddon`, and `settings_save` already persists UI-editable fields to `settings.json` atomically.

## Goals / Non-Goals

**Goals:**
- Use `@xterm/addon-search` with zero background overhead when the find bar is closed.
- Persist `fontSize` (default `14`, clamped `9..=28`) in `settings.json` and apply live via `Terminals.setFontSize()`.
- Read xterm's active buffer directly for `Copy output` without storing duplicate scrollback copies.

**Non-Goals:**
- Regex search mode or search-across-all-tabs.

## Decisions

### 1. `font_size: u16` in `Settings` & `PageSettings`
Add `pub font_size: u16` (default `14`, clamped `9..=28`) to `Settings`, `PageSettings`, and `update_settings_file`. Keep `Settings.fontSize?: number` optional in TS types for existing test fixtures (defaulting to `14`).

### 2. Search bar in `TerminalPane.svelte`
`TerminalSearch.svelte` floats in the top-right corner of `.views` only while `searchOpen` is true. `Terminals` exposes `findNext(query, caseSensitive)`, `findPrevious(query, caseSensitive)`, and `clearSearch()`.

### 3. `AGENT_DECK_NO_USAGE` env guard
In `main.rs` (`start_usage`), skip `limits.start()` when `hidden || std::env::var_os("AGENT_DECK_NO_USAGE").is_some()`.

## Risks / Trade-offs

- **`Ctrl+=` / `Ctrl+-` / `Ctrl+0` shortcuts**: Intercepted in `App.svelte`'s capture-phase shortcut handler only when no dialog is open, so they never interfere with text inputs in dialogs.
