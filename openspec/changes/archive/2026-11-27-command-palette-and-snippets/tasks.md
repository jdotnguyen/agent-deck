# Tasks

## 1. Rust Settings for Snippets

- [x] 1.1 Add `Snippet { label, command }` and `snippets: Vec<Snippet>` (defaulting to `/compact`) to `Settings` in `src-tauri/src/state.rs` and `PageSettings` in `src-tauri/src/sessions.rs`, plus a Rust unit test; verify with `cargo test --manifest-path src-tauri/Cargo.toml state::`.

## 2. Palette Model, Component & HUD Snippets

- [x] 2.1 Add `Snippet` and `Settings.snippets` in `src/lib/types.ts`, `DEFAULT_SNIPPETS` in `src/lib/hud.ts`, `sendCommand()` and `openPicker(group, folder)` in `src/lib/deck.svelte.ts`, and snippet buttons in `src/lib/components/SessionHud.svelte`.
- [x] 2.2 Create `src/lib/palette.ts` and `src/lib/palette.test.ts` (fuzzy search & scoring), create `src/lib/components/CommandPalette.svelte`, and wire `Ctrl+K` in `src/App.svelte`; verify with `npm run check && npm test`.

## 3. E2E Tests & Full Verification

- [x] 3.1 Add Playwright E2E tests in `e2e/palette.spec.ts` (jump to tab, run `Sleep inactive tabs`, open picker for recent project, Escape dismiss) and update `e2e/hud.spec.ts` (clicking `/compact` snippet writes `/compact\r`), then run `cargo test --manifest-path src-tauri/Cargo.toml`, `npm run check`, `npm test`, and `npx playwright test`.
