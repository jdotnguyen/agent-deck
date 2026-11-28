# Tasks

## 1. Backend State Persistence

- [x] 1.1 Add `#[serde(default)] pub recent_folders: Vec<PathBuf>` to `state::State` in `src-tauri/src/state.rs` (preserving it through `with_page_rail` and `restore_plan`), and add Rust unit tests covering backward-compatible deserialization without `recentFolders` and round-trip preservation across `restore_plan` / `with_page_rail`; verify with `cargo test --manifest-path src-tauri/Cargo.toml state::`.

## 2. Rail Model & Recent-Folders LRU

- [x] 2.1 Add `recentFolders: string[]` to `Rail` in `src/lib/types.ts`, add `MAX_RECENT_FOLDERS = 20` and `recordRecentFolder(recent, folder)` in `src/lib/rail.ts`, update `emptyRail()`, `addTab()`, `setGroupRepo()`, and `railFromState()` (seeding from existing tabs and group folders when `saved.recentFolders` is missing/empty), and add Vitest unit tests in `src/lib/rail.test.ts` covering recency ordering, case-insensitive deduplication, 20-item cap, group-folder bumping, and upgrade seeding; verify with `npm test`.

## 3. Recent Projects Picker UI

- [x] 3.1 Update `src/lib/components/Picker.svelte` to remove the `backend.listRepos()` call, populate the `Project` `<select>` from `deck.rail.recentFolders` plus any extra `others` (deduplicated via `folderKey`), disambiguate colliding basenames with `${repoName(path)} — ${path}`, and render a disabled placeholder (`No recent projects — use Browse…`) when empty; update `e2e/picker.spec.ts` (and `e2e/deck.ts` fixtures if needed) to verify recent-projects ordering, recency bumping on tab open, duplicate basename disambiguation, empty-recents `Browse…` flow, and zero `list_repos` calls; verify with `npm run check && npx playwright test e2e/picker.spec.ts`.

## 4. Full Verification

- [x] 4.1 Run the full Rust and frontend verification suite (`cargo test --manifest-path src-tauri/Cargo.toml && npm run check && npm test && npx playwright test`) and verify all tests pass with zero regressions.
