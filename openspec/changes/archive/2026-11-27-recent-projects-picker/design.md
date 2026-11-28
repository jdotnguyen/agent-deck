# Design

## Context

See `proposal.md` for motivation. Today:
- `Picker.svelte` calls `backend.listRepos()` on every open, which runs `repos::repos_under(&settings.root)` on disk and returns `.git` children of `settings.root` plus `settings.root` itself.
- Folders chosen via `Browse…` are held only in Picker's ephemeral `others` state and forgotten as soon as the dialog closes.
- `State` (`src-tauri/src/state.rs`) and `Rail` (`src/lib/types.ts`) are already round-tripped via `app_load` and `state_save`, and `restore_plan` preserves all fields on `State` other than pruned tabs and cleared `process` records.

## Goals / Non-Goals

**Goals:**
- Persist an LRU `recentFolders` list directly on `State` / `Rail` with zero new Tauri IPC commands and backward-compatible `#[serde(default)]` deserialization.
- Keep `rail.ts` pure and unit-tested: `addTab()` and `setGroupRepo()` maintain `recentFolders`, and `railFromState()` seeds `recentFolders` from existing tabs/groups on first upgrade from a state file without `recentFolders`.
- Remove the `listRepos()` disk scan from `Picker.svelte` so opening the picker is instant and works identically across any drive or directory.
- Handle empty recents and duplicate folder basenames cleanly in the picker UI.

**Non-Goals:**
- Removing `settings.root` or `repos::list_repos` from `settings.json` / Rust (kept for backward compatibility with existing `settings.json` files; `Picker.svelte` simply stops calling `list_repos`).
- Pinning, starring, or manually removing individual entries from `recentFolders` (can be added later if needed).
- Checking on disk whether each recent folder still exists on picker open (avoids disk I/O; starting a session in a missing folder already surfaces a clear error).

## Decisions

### 1. Store `recentFolders` on `State` / `Rail`
Add `#[serde(default)] pub recent_folders: Vec<PathBuf>` to `state::State` (serialized as `recentFolders`) and `recentFolders: string[]` to `Rail` in `src/lib/types.ts` (optional on raw saved input in `railFromState`).
- **Why**: Piggybacks on existing `app_load` / `state_save` atomic persistence, stays in sync with `addTab` and `setGroupRepo` edits in a single save, and requires no new IPC commands or extra JSON files.
- **Alternative considered**: A separate `recent.json` file + `list_recent_folders` IPC command — rejected as unnecessary plumbing and an extra file to keep consistent.

### 2. Pure LRU helper in `src/lib/rail.ts`
Add `MAX_RECENT_FOLDERS = 20` and `recordRecentFolder(recent: readonly string[], folder: string): string[]`:
- Trims and ignores empty strings.
- Removes any existing entry matching `folderKey(folder)` (case-insensitive, normalized separators, no trailing slash) and prepends `folder`.
- Slices to `MAX_RECENT_FOLDERS`.
- Called automatically in `addTab()` (with `spec.folder`) and `setGroupRepo()` (when `repo` is non-null).
- In `railFromState()`: if `saved.recentFolders` is present and non-empty, normalize/deduplicate/cap it; if missing or empty, seed it from existing `tabs` (active tab first, then remaining tabs in rail order) and `groups` (`group.repo`), deduplicated via `folderKey`.

### 3. Picker folder list & label disambiguation in `Picker.svelte`
- Remove `backend.listRepos()` from `load()` and drop `repos` state.
- Compute `folders` from `[...deck.rail.recentFolders, ...others]` deduplicated by `folderKey` (preserving recency order first, then any `from` / `Browse…` / `Group` folder not yet in recents).
- Default `folder` to `from` (normalized to the matching entry in `folders` if present), else `folders[0]?.path ?? ''`.
- Label each option with `repoName(path)`; if two or more listed folders have the same lowercase `repoName(path)`, show `${repoName(path)} — ${path}` for those colliding entries so the user can tell them apart.
- When `folders.length === 0`, render a disabled placeholder `<option value="">No recent projects — use Browse…</option>` so the `<select>` is never blank and `Start` stays disabled until `Browse…` picks a folder.
- Update the field label from `Repo` to `Project` (matching the user's terminology and non-git folder support).

## Risks / Trade-offs

- **Existing E2E tests referencing `combobox` named `Repo` or `scenario.repos`**: Updating the label to `Project` and removing `listRepos()` means `e2e/picker.spec.ts` (and `e2e/deck.ts` fixtures if needed) must be updated to match the new behavior. → Covered explicitly in `tasks.md` and verified with the full Playwright suite.
- **Removed/moved folder stays in recent list**: Since we skip disk existence checks on picker open to keep it zero-I/O, a deleted folder can appear until it ages out of the 20-item LRU. → Acceptable trade-off; user can simply pick another entry or `Browse…`.
