# Tasks

## 1. Rust Telemetry & Settings

- [x] 1.1 Add `clear_at: u8` (default `75`) to `Settings` in `src-tauri/src/state.rs` and `PageSettings` in `src-tauri/src/sessions.rs`, add `default_effort` reading to `src-tauri/src/agents.rs` (`ModelList.default_effort`), and add `AgentHomes.antigravity_brain` + transcript file lookup helpers for Claude, Codex, and Antigravity; verify with `cargo test --manifest-path src-tauri/Cargo.toml agents:: state::`.
- [x] 1.2 Create `src-tauri/src/telemetry.rs` with tail-reading JSONL parsers for Claude Code, Codex, and Antigravity (`TabTelemetry`), wire `read_telemetry` into `src-tauri/src/sessions.rs`, emit `tab-telemetry` from `src-tauri/src/main.rs` on `Finished`/`Waiting` status updates (plus register `tab_telemetry` command), and add Rust unit tests covering all three transcript formats, 64 KB / 512 KB tail fallback, and missing files; verify with `cargo test --manifest-path src-tauri/Cargo.toml telemetry::`.

## 2. Frontend HUD State & Component

- [x] 2.1 Add `TabTelemetry`, `Settings.clearAt`, `AgentOptions.models.defaultEffort`, `onTabTelemetry`, and `tabTelemetry` to `src/lib/types.ts` and `src/lib/backend.ts`; create `src/lib/hud.ts` (token formatting, threshold levels, Antigravity model/effort splitting, clear command mapping) with Vitest unit tests in `src/lib/hud.test.ts`; verify with `npm test`.
- [x] 2.2 Wire `telemetry`, `defaultEfforts`, and `clearTab()` in `src/lib/deck.svelte.ts`, build `src/lib/components/SessionHud.svelte`, and mount it in `src/lib/components/TerminalPane.svelte`; update `e2e/harness.ts` to support `tab-telemetry` events and `tab_telemetry` IPC, and add Playwright E2E tests in `e2e/hud.spec.ts` covering Claude/Codex/Antigravity HUD display, live model/context updates, clear-threshold alert state, 1-click `/clear` & `/new` terminal writes, and shell-tab hiding; verify with `npm run check && npx playwright test e2e/hud.spec.ts`.

## 3. Full Verification

- [x] 3.1 Run the full Rust and frontend verification suite (`cargo test --manifest-path src-tauri/Cargo.toml`, `npm run check`, `npm test`, `npx playwright test`) and verify all tests pass with zero regressions.
