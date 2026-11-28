# Proposal

## Why

Threshold and snippet settings (`clearAt`, `lowQuota`, `scrollback`, and HUD `snippets`) currently require manually locating and editing `%APPDATA%\agent-deck\settings.json` and restarting the app. Adding a lightweight Settings modal inside `agent-deck` lets users adjust these values live and persist them atomically without touching JSON files or leaving the app.

## What Changes

- **Settings persistence command in Rust**: Add `state::update_settings_file` and a `settings_save` Tauri command that merges updated `scrollback`, `lowQuota`, `clearAt`, and `snippets` into `%APPDATA%\agent-deck\settings.json` atomically (preserving `root`, `actionsFile`, `flags`, and `programs` untouched).
- **Settings modal UI (`SettingsDialog.svelte`)**:
  - Accessible via a gear (`⚙`) button in the rail header, `Ctrl+,`, or the `Settings` action in the `Ctrl+K` command palette.
  - Edits `clearAt` (10–100%), `lowQuota` (10–100%), `scrollback` (500–50,000 lines), and the list of quick-command HUD `snippets` (add, edit label/command, remove).
  - Applies saved changes immediately to `Deck.settings` and `Deck.terminals.scrollback` without requiring a restart.
  - Zero background resource cost: only mounted while open.

## Capabilities

### New Capabilities

- `settings-ui`: In-app modal to view, edit, and atomically persist user settings (`clearAt`, `lowQuota`, `scrollback`, and HUD `snippets`) with immediate live effect.

### Modified Capabilities

<!-- None: adds a new settings-ui capability. -->

## Impact

- **Rust backend (`src-tauri/src/state.rs`, `src-tauri/src/sessions.rs`, `src-tauri/src/main.rs`)**: Add `update_settings_file` helper + unit test, `settings_save` command, and register it in `main.rs`.
- **Frontend (`src/lib/backend.ts`, `src/lib/deck.svelte.ts`, `src/lib/components/SettingsDialog.svelte`, `src/lib/components/Rail.svelte`, `src/lib/components/CommandPalette.svelte`, `src/App.svelte`)**: Add `saveSettings` IPC, `Deck.updateSettings()`, `SettingsDialog.svelte`, rail gear button, `Ctrl+,` shortcut, and palette action.
- **E2E tests (`e2e/harness.ts`, `e2e/settings.spec.ts`)**: Mock `settings_save` in harness and cover opening Settings, editing thresholds and snippets, saving, and live HUD update.
