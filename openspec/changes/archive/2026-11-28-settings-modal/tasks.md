# Tasks

## 1. Rust Settings Save Command

- [x] 1.1 Add `state::update_settings_file` in `src-tauri/src/state.rs` (clamping `clear_at`, `low_quota`, `scrollback`, filtering blank snippets, preserving `root`/`actions_file`/`flags`/`programs`, writing atomically) with a Rust unit test; make `PageSettings` `Deserialize` and add `settings_save` in `src-tauri/src/sessions.rs` and register it in `src-tauri/src/main.rs`; verify with `cargo test --manifest-path src-tauri/Cargo.toml state::`.

## 2. Frontend Settings Modal & Wiring

- [x] 2.1 Add `saveSettings` to `src/lib/backend.ts`, `setScrollback()` to `src/lib/terminals.ts`, and `updateSettings()` to `src/lib/deck.svelte.ts`; create `src/lib/components/SettingsDialog.svelte` and wire entry points in `src/lib/components/Rail.svelte`, `src/lib/components/CommandPalette.svelte`, and `src/App.svelte` (`Ctrl+,`); verify with `npm run check`.

## 3. E2E Tests & Full Verification

- [x] 3.1 Update `e2e/harness.ts` (`settings_save` IPC) and create `e2e/settings.spec.ts` covering opening via `Ctrl+,` and rail button, cancelling without saving, saving new thresholds and custom snippets, and immediate HUD reflection; run `cargo test --manifest-path src-tauri/Cargo.toml`, `npm run check`, `npm test`, and `npx playwright test`.
