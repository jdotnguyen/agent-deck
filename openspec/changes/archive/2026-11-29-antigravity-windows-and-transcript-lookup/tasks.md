# Tasks

## 1. Antigravity context windows

- [x] 1.1 In `telemetry.rs`, have `parse_antigravity_tail` use `claude_window(Some(model), None, used)` for models containing `claude`, and a 200k-or-1M-past-200k window for models containing `gpt`. Verify with `cargo test telemetry`.
- [x] 1.2 Add telemetry tests for `claude-opus-5-5-high` (1M), `claude-sonnet-4-5-high` (200k), `gpt-oss-120b-medium` at 100k (200k) and at 250k (1M), and keep the Gemini test passing. Verify with `cargo test telemetry`.
- [x] 1.3 Check that the existing Claude Code telemetry tests match the updated `session-hud` scenarios (the `claude-sonnet-5-5` example at 1M, older models at 200k). Verify with `cargo test telemetry`.

## 2. Antigravity pool matching

- [x] 2.1 In `usage.rs`, add `other_pool(model)` (lowercase, contains `claude` or `gpt`) and use it in both `headline_limits` and `low_limits`. Verify that `cargo test usage` passes unchanged.
- [x] 2.2 Add a `usage.rs` test where the picked model `anthropic/claude-sonnet-5-5` with a full "Claude and GPT" pool appears in `low_limits`, and `gemini-4-neon-medium` checks only the Gemini pool. Verify with `cargo test usage`.

## 3. Codex transcript lookup

- [x] 3.1 In `agents.rs`, add a process-wide session id → path cache to `codex_transcript_file`, used only while the cached file still exists. Verify with a test that finds a file, then deletes it and finds a second file with the same id somewhere else.
- [x] 3.2 Replace the full listing in `codex_transcript_file` with a descending year, month and day walk that returns the first file name containing the id. Keep the newest-first first-line read as the fallback. Verify with tests for a name match in an older day folder, and for a file whose name lacks the id but whose `session_meta` matches.
- [x] 3.3 Run the full Rust suite (`npm run test:rust`) and verify that it passes.

## Workflow follow-up

- Archive the change after review, which updates `openspec/specs/session-hud` and `openspec/specs/agent-usage`.
