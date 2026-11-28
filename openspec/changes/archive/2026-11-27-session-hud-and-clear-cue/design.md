# Design

## Context

See `proposal.md` for motivation. In the current codebase:
- `main.rs` (`start_status_events`) already receives every `status::Update` on turn completion (`Status::Finished` / `Status::Waiting`) and calls `sessions.reported()` / `sessions.discover()`.
- `agents.rs` already knows the exact paths to Claude Code's `projects/<dir>/<id>.jsonl`, Codex's `sessions/YYYY/MM/DD/rollout-*.jsonl`, and Antigravity's `brain/<id>/.system_generated/logs/transcript.jsonl` (under `~/.gemini/antigravity-cli/brain`).
- `TerminalPane.svelte` renders `.views` (flex: 1) and `<Banner {deck} />` inside a vertical flex container `.pane`, making a thin top bar above `.views` zero-friction with `ResizeObserver`-driven terminal refitting.

## Goals / Non-Goals

**Goals:**
- Event-driven, zero-polling telemetry: only tail-read the last 64 KB of a single JSONL file when a tab's turn settles or its session id is discovered.
- Deterministic, accurate model + effort + context % for Claude Code, Codex, and Antigravity.
- 1-click clear action that sends the agent's native reset command straight to the PTY and refocuses xterm.
- Clean pure functions in Rust (`telemetry.rs`) and TypeScript (`hud.ts`) with thorough unit and E2E tests.

**Non-Goals:**
- Polling transcript files on a timer while an agent is mid-turn (avoids background CPU/disk wakeups).
- Automatically sending `/clear` without the user clicking the button.
- Changing how `agent-usage` (5-hour / weekly quota limits in `UsageStrip.svelte`) works.

## Decisions

### 1. New `src-tauri/src/telemetry.rs` module
Pure tail-reading parsers that seek to `max(0, file_len - 64 KiB)`, split lines (skipping the first partial line when seeking mid-file), and scan backwards for the latest usage record:
- **Claude Code**: Latest line where `message.usage` exists.
  - `used = input_tokens + cache_creation_input_tokens + cache_read_input_tokens + output_tokens`
  - `model = message.model`
  - `window = 1_000_000` if `model` or `tab.model` contains `[1m]` (case-insensitive), else `200_000`.
- **Codex**: Latest `event_msg` line with `payload.type == "token_count"` and `payload.info.last_token_usage`.
  - `used = last_token_usage.input_tokens + last_token_usage.output_tokens` (Codex's `input_tokens` already includes `cached_input_tokens`)
  - `window = payload.info.model_context_window` (exact value from Codex!)
  - Also scans backwards for `turn_context` (`payload.model`, `payload.effort`) if present.
- **Antigravity**: Latest line with `type == "PLANNER_RESPONSE"` and `input_tokens` present.
  - `used = input_tokens + cache_read_tokens.unwrap_or(0) + output_tokens.unwrap_or(0)`
  - `model = line.model`
  - `window = 200_000` if `model` matches `claude|gpt` (case-insensitive), else `1_000_000` (Gemini).

### 2. Event-driven refresh hook in `main.rs` + `sessions.rs`
In `main.rs`'s `start_status_events` callback, after `sessions.reported` / `sessions.discover`:
- Whenever `update.status` is `Status::Finished` or `Status::Waiting` (or `update.session_id.is_some()`), spawn a lightweight background read (via `std::thread::spawn` or `tauri::async_runtime::spawn_blocking`) calling `sessions.read_telemetry(&update.tab)` and emit `"tab-telemetry"` with `TabTelemetry` if available.
- Also add a `tab_telemetry(tab: String)` Tauri command so the frontend can request an initial read once when a restored/resumed tab becomes active (if not yet populated).

### 3. Default effort & Antigravity model/effort splitting
- Extend `AgentOptions.models` with `defaultEffort: string | null`:
  - Claude Code: read `effortLevel` from `~/.claude/settings.json` (falling back to `modelSettings[defaultModel].effortLevel` if present).
  - Codex: read `model_reasoning_effort` from `~/.codex/config.toml`.
  - Antigravity: `null` (effort is embedded in the model ID suffix like `-low`, `-medium`, `-high`, `-xhigh`, `-max`; `hud.ts` splits that suffix into `{ model, effort }` for display!).

### 4. `SessionHud.svelte` + `hud.ts`
- Pure helpers in `src/lib/hud.ts`:
  - `formatTokens(n)`: e.g. `132k`, `1.0M`, `850`.
  - `contextLevel(percent, clearAt)`: `'clear'` when `percent >= clearAt`, `'filling'` when `percent >= Math.max(0, clearAt - 15)`, else `'ok'`.
  - `splitAntigravityModel(model)`: strips trailing `-low` / `-medium` / `-high` / `-xhigh` / `-max` (or ` (Medium)` etc.) into `{ model, effort }`.
  - `clearCommand(agent)`: `'/new'` for Codex, `'/clear'` for Claude Code and Antigravity.
- `SessionHud.svelte` mounts at the top of `TerminalPane.svelte` above `.views` when the active tab is not a `shell` tab.
- Clicking the clear button calls `deck.clearTab(tab.id)`, which writes `${clearCommand(tab.agent)}\r` via `backend.writeTerminal` and refocuses `deck.terminals.focus()`.

## Risks / Trade-offs

- **Claude Code / Antigravity context window assumptions**: Unlike Codex (which logs `model_context_window` directly), Claude Code and Antigravity JSONL files do not include the window size field. → Using well-known defaults (200k for Claude / 1M for `[1m]` and Gemini) is accurate for current models and easy to update in one table in `telemetry.rs`.
- **Large JSONL lines (> 64 KB)**: A single tool output line near the tail could exceed 64 KB. → If the last 64 KB has no usage record, retry once with a 512 KB tail before returning `None`.
