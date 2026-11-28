# Proposal

## Why

Inspecting long agent outputs currently requires manually scrolling to find errors or file names, terminal font size is hardcoded to 14px, copying a tab's full output for handoff or issue reporting requires dragging a selection across scrollback, and sandbox testing needs an explicit opt-out from background usage CLI fetches. Adding `Ctrl+F` terminal search, `Ctrl+=`/`-`/`0` font zoom (persisted in `settings.json` and editable in Settings), 1-click buffer copy, and an `AGENT_DECK_NO_USAGE` guard delivers all four with zero idle CPU/RAM cost.

## What Changes

- **Terminal Search (`Ctrl+F`)**: Integrate `@xterm/addon-search` in `Terminals` and mount a compact `TerminalSearch.svelte` overlay bar in `TerminalPane.svelte` when `Ctrl+F` is pressed (Next, Previous, Case-sensitive toggle, Escape to close and clear highlights).
- **Terminal Font Size / Zoom (`Ctrl+=`, `Ctrl+-`, `Ctrl+0`)**: Persist `fontSize` (default `14`, clamped `9..=28`) in `Settings` / `PageSettings`, expose it in `SettingsDialog.svelte`, and wire `Ctrl+=` / `Ctrl+-` / `Ctrl+0` in `App.svelte` to adjust font size live and refit the visible terminal.
- **Copy Terminal Output**: Add `Terminals.readBuffer(tab)` and `Deck.copyOutput(tab)` to copy a tab's scrollback buffer to the clipboard from the tab context menu (`Copy output`) and `Ctrl+K` command palette (`Copy terminal output`).
- **Sandbox safety guard (`AGENT_DECK_NO_USAGE=1`)**: Skip background usage-limit CLI fetches in `main.rs` when `AGENT_DECK_NO_USAGE` is set.

## Capabilities

### New Capabilities

<!-- None: extends terminal-sessions and settings-ui. -->

### Modified Capabilities

- `terminal-sessions`: Supports `Ctrl+F` scrollback search, `Ctrl+=`/`-`/`0` font zoom with live refit, and copying a tab's terminal buffer to the clipboard.
- `settings-ui`: Includes `Terminal font size (px)` in the Settings modal and persists `fontSize` atomically.

## Impact

- **Rust backend (`src-tauri/src/state.rs`, `src-tauri/src/sessions.rs`, `src-tauri/src/main.rs`)**: Add `font_size: u16` (default `14`) to `Settings` / `PageSettings` / `update_settings_file`, and honor `AGENT_DECK_NO_USAGE` in `start_usage`.
- **Frontend (`package.json`, `src/lib/types.ts`, `src/lib/terminals.ts`, `src/lib/deck.svelte.ts`, `src/lib/components/TerminalSearch.svelte`, `src/lib/components/TerminalPane.svelte`, `src/lib/components/SettingsDialog.svelte`, `src/lib/components/Rail.svelte`, `src/lib/components/CommandPalette.svelte`, `src/App.svelte`)**: Search addon + bar, font zoom shortcuts + Settings field, and copy buffer action.
- **E2E tests (`e2e/terminal.spec.ts`, `e2e/settings.spec.ts`)**: Cover `Ctrl+F` search, `Ctrl+=`/`-`/`0` zoom, `Copy output`, and `fontSize` in Settings.
