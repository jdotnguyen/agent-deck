# Proposal

## Why

Relying on an LLM prompt rule to report its own model/effort and warn when to `/clear` is unreliable—models cannot see their true context-window fill percentage, and prompt rules degrade right when context gets full. Because `agent-deck` already owns the terminal PTY, launch settings, hook events, and local session transcript paths for Claude Code, Codex, and Antigravity, it can display each tab's exact agent, model, effort level, and deterministic context-window usage with a clear-context cue and 1-click reset button at near-zero CPU/RAM cost.

## What Changes

- **Event-driven session telemetry in Rust**: Read the tail (last 64 KB) of the active session's local `.jsonl` transcript whenever a turn finishes (`Finished` / `Waiting`) or a resumed session loads—never on a polling timer:
  - **Claude Code**: Parse `message.model` and `message.usage` (`input_tokens + cache_creation_input_tokens + cache_read_input_tokens + output_tokens`) against the model's context window (200k default, 1M for `[1m]` variants).
  - **Codex**: Parse `event_msg` (`token_count`) for `last_token_usage` and the CLI-reported `model_context_window`.
  - **Antigravity**: Parse `PLANNER_RESPONSE` for `model` and `input_tokens + cache_read_tokens + output_tokens` against the model pool's context window (1M for Gemini, 200k for Claude/GPT pools).
- **Accurate model & effort resolution per agent**: Combine live transcript model, tab overrides (`tab.model`, `tab.effort`), and CLI defaults (`~/.claude/settings.json`, `~/.codex/config.toml`, `~/.gemini/antigravity-cli/settings.json`), formatting effort appropriately for each agent (including extracting effort from Antigravity model names like `gemini-4-neon-medium`).
- **Session HUD bar above the terminal**: Add a compact, single-row HUD bar in `TerminalPane.svelte` for agent tabs (hidden on `shell` tabs) showing:
  - Agent icon + name, effective model name, and effective effort level.
  - Context-window fill bar and readout (e.g., `65k / 200k (32%)`), coloured green (`ok`), amber (`filling`, within 15% of threshold), or red (`clear`, at or above configurable `clearAt` threshold, default `75%`) with a `"Clear recommended"` cue.
  - A 1-click clear button (`/clear` for Claude Code and Antigravity, `/new` for Codex) that writes the command to the tab's PTY and refocuses the terminal.
- **Configurable threshold**: Add `clearAt` (default `75`, percent) to `Settings` (`settings.json`) and `PageSettings`.

## Capabilities

### New Capabilities

- `session-hud`: Displays each agent tab's live model name, effort level, deterministic context-window usage, and a threshold-based clear-conversation cue with a 1-click reset action.

### Modified Capabilities

<!-- None: existing capabilities are unchanged; this adds a new HUD capability. -->

## Impact

- **Rust backend**: New `src-tauri/src/telemetry.rs` (tail-read JSONL parsers + context-window lookup + unit tests), small additions to `src-tauri/src/agents.rs` (default effort readers + transcript path helpers), `src-tauri/src/state.rs` (`Settings.clear_at`), `src-tauri/src/sessions.rs` (`PageSettings.clear_at` + telemetry refresh helper), and `src-tauri/src/main.rs` (emit `tab-telemetry` event on turn completion/session discovery).
- **Frontend**: `src/lib/types.ts` (`TabTelemetry`, `Settings.clearAt`), `src/lib/backend.ts` (`onTabTelemetry`), `src/lib/deck.svelte.ts` (`telemetry` map, `defaultEfforts`, `clearTab()`), new `src/lib/components/SessionHud.svelte` mounted in `src/lib/components/TerminalPane.svelte`.
- **Tests**: Rust unit tests for Claude, Codex, and Antigravity JSONL tail parsing; Vitest unit tests for HUD formatting/thresholds; Playwright E2E tests in `e2e/hud.spec.ts`.
