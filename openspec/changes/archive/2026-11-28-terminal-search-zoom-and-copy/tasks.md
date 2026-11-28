# Tasks

## 1. Rust Font Size & Sandbox Usage Guard

- [x] 1.1 Add `font_size: u16` (default `14`, clamped `9..=28`) to `Settings` / `update_settings_file` in `src-tauri/src/state.rs` and `PageSettings` in `src-tauri/src/sessions.rs`, update Rust unit tests, and honor `AGENT_DECK_NO_USAGE` in `src-tauri/src/main.rs`; verify with `cargo test --manifest-path src-tauri/Cargo.toml state::`.

## 2. Frontend Search, Zoom & Copy Output

- [x] 2.1 Add `SearchAddon`, `findNext`/`findPrevious`/`clearSearch`, `setFontSize`, and `readBuffer` to `src/lib/terminals.ts`; add `fontSize` to `src/lib/types.ts`, `SettingsDialog.svelte`, and `Deck` (`zoom()`, `copyOutput()`); create `src/lib/components/TerminalSearch.svelte`, mount it in `TerminalPane.svelte`, wire `Ctrl+F` and `Ctrl+=`/`-`/`0` in `App.svelte`, and add `Copy output` to `Rail.svelte` and `CommandPalette.svelte`.

## 3. E2E Tests & Full Verification

- [x] 3.1 Add Playwright tests in `e2e/terminal.spec.ts` (`Ctrl+F` search, `Ctrl+=`/`0` zoom, `Copy output`) and update `e2e/settings.spec.ts` (`fontSize`), then run `cargo test --manifest-path src-tauri/Cargo.toml`, `npm run check`, `npm test`, and `npx playwright test`.
