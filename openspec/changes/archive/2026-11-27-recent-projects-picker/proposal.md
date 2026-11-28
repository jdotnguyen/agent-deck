# Proposal

## Why

Opening the new-tab picker currently scans a single hardcoded `settings.root` folder for `.git` subdirectories on every open, while forgetting any project outside that root as soon as the dialog closes. Replacing the root-folder scan with a persisted list of recently opened projects (alongside the existing `Browse…` button) works across any drive or directory, remembers projects you actually use, and avoids unnecessary disk scans.

## What Changes

- **Persist recently opened projects**: Add `recentFolders` (most-recently-used list, capped at 20 entries, case-insensitively deduplicated) to persisted app state (`state.json` / `Rail`).
- **Record recents automatically**: Bump a folder to the top of `recentFolders` whenever a tab is opened in it or a group is assigned that folder. On first load from an older `state.json` without `recentFolders`, seed it from existing tabs and group folders so current projects appear immediately.
- **List only recent projects + `Browse…` in the new-tab picker**: Update the picker's folder dropdown (`Project`) to show the user's recent projects (most recent first) plus any folder preselected from a group or chosen via `Browse…`, instead of scanning `settings.root` with `list_repos()`.
- **Clean empty and duplicate states**: When no recent projects exist yet, show a clear placeholder prompting `Browse…` (and keep `Start` disabled until a folder is chosen). When two recent projects share the same folder name, disambiguate them in the dropdown with their full path.

## Capabilities

### New Capabilities

<!-- None: this change modifies the existing new-tab-launcher capability. -->

### Modified Capabilities

- `new-tab-launcher`: Replace the root-folder `.git` repo listing with recently opened projects (most recent first) persisted across restarts, while preserving `Browse…` and group-folder preselection.

## Impact

- **Backend (`src-tauri/src/state.rs`)**: Add `#[serde(default)] pub recent_folders: Vec<PathBuf>` to `State` (backward-compatible with existing `state.json` files) and add a Rust round-trip test.
- **Frontend state & model (`src/lib/types.ts`, `src/lib/rail.ts`, `src/lib/rail.test.ts`)**: Add `recentFolders` to `Rail`, add pure LRU helper `recordRecentFolder()`, update `addTab()`, `setGroupRepo()`, and `railFromState()`, and add unit tests.
- **Picker UI (`src/lib/components/Picker.svelte`)**: Remove the `listRepos()` call, populate the `Project` dropdown from `deck.rail.recentFolders` + `others`, disambiguate duplicate basenames, and handle the empty-recents state.
- **E2E tests (`e2e/picker.spec.ts`, `e2e/deck.ts`)**: Update picker E2E tests to cover recent-projects ordering, recency updates on tab open, duplicate basename disambiguation, empty recents + `Browse…`, and group-folder preselection.
