# Tasks

## 1. Rust State & Restore Plan

- [x] 1.1 Add `#[serde(default)] pub sleeping: bool` to `Tab` and `default_agent` / `default_model` / `default_effort` to `Group` in `src-tauri/src/state.rs`, update `restore_plan` to keep sleeping tabs in `state.tabs` without adding them to `starts` (preferring an awake `active_tab` when available), and add Rust unit tests; verify with `cargo test --manifest-path src-tauri/Cargo.toml state::`.

## 2. Rail Model & Deck Lifecycle

- [x] 2.1 Update `src/lib/types.ts` (`Status` with `'sleeping'`, `Tab.sleeping`, `Group.defaultAgent`/`defaultModel`/`defaultEffort`), add `setTabSleeping` / `setGroupSleeping` and per-group default recording in `addTab` in `src/lib/rail.ts`, and add Vitest unit tests in `src/lib/rail.test.ts`; verify with `npm test`.
- [x] 2.2 Wire `sleepTab`, `sleepGroup`, `sleepInactive`, `wakeTab`, sleeping boot initialization, and click-to-wake in `src/lib/deck.svelte.ts`; update `StatusMark.svelte`, `TabRow.svelte`, `Rail.svelte` (Sleep/Wake/Sleep group menus), `TerminalPane.svelte` (sleeping tab wake prompt when active tab is sleeping), and `Picker.svelte` (preselect group defaults on open and on group switch); verify with `npm run check`.

## 3. E2E Tests & Full Verification

- [x] 3.1 Add Playwright E2E tests in `e2e/rail.spec.ts` (sleep/wake single tab, sleep group, sleeping tab stays asleep on boot, closing sleeping tab without prompt) and `e2e/picker.spec.ts` (group remembers agent/model/effort and preselects them in Picker), then run the full Rust + frontend suite (`cargo test`, `npm run check`, `npm test`, `npx playwright test`).
