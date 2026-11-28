# Proposal

## Why

With many tabs and project groups open, switching tabs via `Ctrl+Tab` or hunting with the mouse slows down multi-agent workflows, and repetitive slash commands like `/compact` still require manual typing in each terminal. Adding a keyboard-driven `Ctrl+K` Command Palette and 1-click quick-command snippets in the Session HUD speeds up navigation and routine commands with zero background CPU or RAM overhead.

## What Changes

- **Command Palette (`Ctrl+K`)**:
  - Add a keyboard-first modal opened with `Ctrl+K` (and closed with `Escape`) that fuzzy-searches across open tabs, groups, recent projects, and workspace actions (`New tab`, `Sleep inactive tabs`, `Clear current tab`, `Toggle rail`).
  - Arrow keys navigate results and `Enter` runs the selected item (jumping to/waking a tab, opening the picker for a group or recent project, or running an action).
  - Zero background resource cost: only mounted while open.
- **Quick-command snippets in the Session HUD**:
  - Add configurable `snippets` (`[{ label, command }]`) to `Settings` / `PageSettings` (defaulting to `[{ label: "/compact", command: "/compact" }]`).
  - Render compact 1-click snippet buttons beside `/clear` (or `/new`) in `SessionHud.svelte`; clicking a snippet sends `<command>\r` to the active tab's terminal and returns focus to the terminal.

## Capabilities

### New Capabilities

- `command-palette`: Fuzzy keyboard palette (`Ctrl+K`) to jump to tabs, launch into groups or recent projects, and trigger workspace actions.

### Modified Capabilities

- `session-hud`: Adds configurable 1-click quick-command snippet buttons beside the clear button in the session HUD.

## Impact

- **Rust backend (`src-tauri/src/state.rs`, `src-tauri/src/sessions.rs`)**: Add `Snippet { label, command }` and `Settings.snippets` (with `#[serde(default)]` defaulting to `/compact`) and forward to `PageSettings`.
- **Frontend (`src/lib/types.ts`, `src/lib/palette.ts`, `src/lib/palette.test.ts`, `src/lib/deck.svelte.ts`, `src/lib/components/CommandPalette.svelte`, `src/lib/components/SessionHud.svelte`, `src/App.svelte`)**: Fuzzy palette helper + modal, `Ctrl+K` shortcut, `Deck.sendCommand()` and `Deck.openPicker(group, folder)`, and snippet buttons in `SessionHud.svelte`.
- **E2E tests (`e2e/palette.spec.ts`, `e2e/hud.spec.ts`)**: Cover `Ctrl+K` filtering/navigation/actions and clicking HUD snippets.
