# Tasks

## 1. Rust Tab Pinning & Open Folder Command

- [x] 1.1 Add `#[serde(default)] pub pinned: bool` to `Tab` in `src-tauri/src/state.rs` (updating test helpers in `state.rs`, `agents.rs`, and `telemetry.rs`) and add `#[tauri::command] pub fn open_folder(folder: PathBuf)` in `src-tauri/src/repos.rs` registered in `src-tauri/src/main.rs`; verify with `cargo test --manifest-path src-tauri/Cargo.toml`.

## 2. Frontend Rail Model, Deck & UI

- [x] 2.1 Add `Tab.pinned` to `src/lib/types.ts`, `openFolder` to `src/lib/backend.ts`, `setTabPinned` and `nextUrgentTab` to `src/lib/rail.ts` with Vitest unit tests in `src/lib/rail.test.ts`; wire `pinTab`, `duplicateTab`, `jumpUrgent`, and pinned exemption in `sleepInactive` in `src/lib/deck.svelte.ts`; update `TabRow.svelte`, `Rail.svelte` (urgent badge, Pin/Duplicate tab menu, Open in Explorer / Copy folder path group menu), and `App.svelte` (`Ctrl+Shift+U`, `Ctrl+Shift+D`).

## 3. E2E Tests & Full Verification

- [x] 3.1 Add `open_folder` to `e2e/harness.ts` and Playwright tests in `e2e/rail.spec.ts` covering `Ctrl+Shift+U` / urgent badge, pinning + `Sleep inactive` exemption, `Ctrl+Shift+D` duplication, and `Open in Explorer` / `Copy folder path`; run `cargo test --manifest-path src-tauri/Cargo.toml`, `npm run check`, `npm test`, and `npx playwright test`.
