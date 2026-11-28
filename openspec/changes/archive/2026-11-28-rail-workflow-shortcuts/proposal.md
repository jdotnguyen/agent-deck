# Proposal

## Why

When juggling many agent tabs across multiple repos, finding which tab is waiting for input, protecting a long-running dev server or `/goal` agent from `Sleep inactive tabs`, spinning up a second tab in the same repo, or opening a group's folder in File Explorer all take extra clicks. Adding four zero-background-cost rail shortcuts (`Ctrl+Shift+U` urgent jump + rail badge, tab pinning, `Ctrl+Shift+D` tab duplication, and group folder quick actions) streamlines everyday multi-agent work without adding any polling or background processes.

## What Changes

- **Jump to next urgent tab (`Ctrl+Shift+U` + rail badge)**: Add `nextUrgentTab()` in `rail.ts` (prioritizing `waiting` → `failed` → marked `finished`), wire `Ctrl+Shift+U` in `App.svelte`, and show a clickable attention badge at the top of `Rail.svelte` whenever tabs need input.
- **Pin tabs (exempt from `Sleep inactive tabs`)**: Persist `pinned: bool` (default `false`) on `Tab` in `state.json` / `Rail`, add `Pin` / `Unpin` to tab context menus, place pinned tabs at the top of their group with a subtle pin mark, and skip pinned tabs in `Deck.sleepInactive()`.
- **Duplicate tab (`Ctrl+Shift+D` + tab menu)**: Add `Deck.duplicateTab(id)` to open a fresh tab with the same agent, folder, group, model, effort, and command, wired to `Ctrl+Shift+D` and the tab context menu.
- **Group folder quick actions**: Add an `open_folder` Tauri command (`explorer.exe`) plus `Open in Explorer` and `Copy folder path` items on foldered group menus.

## Capabilities

### New Capabilities

<!-- None: extends tab-groups. -->

### Modified Capabilities

- `tab-groups`: Supports jumping to the next urgent tab (`Ctrl+Shift+U` / badge), pinning tabs (exempt from `Sleep inactive tabs`), duplicating tabs (`Ctrl+Shift+D` / menu), and opening or copying a foldered group's path.

## Impact

- **Rust backend (`src-tauri/src/state.rs`, `src-tauri/src/repos.rs`, `src-tauri/src/main.rs`, test helpers in `agents.rs` & `telemetry.rs`)**: Add `pinned: bool` to `Tab` (`#[serde(default)]`) and `open_folder` command.
- **Frontend (`src/lib/types.ts`, `src/lib/backend.ts`, `src/lib/rail.ts`, `src/lib/rail.test.ts`, `src/lib/deck.svelte.ts`, `src/lib/components/TabRow.svelte`, `src/lib/components/Rail.svelte`, `src/App.svelte`)**: Pinning, urgent-tab jump, duplication, and group folder menu actions.
- **E2E tests (`e2e/harness.ts`, `e2e/rail.spec.ts`)**: Mock `open_folder` in harness and cover urgent jump, pinning + `Sleep inactive`, duplicating tabs, and group `Open in Explorer` / `Copy folder path`.
