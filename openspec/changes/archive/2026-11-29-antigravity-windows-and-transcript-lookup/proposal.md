# Proposal

## Why

Claude tabs were fixed to stop assuming a 200k context window, but Antigravity tabs still use 200k for every Claude model. As a result, the HUD shows Claude Opus 5.5 and Sonnet 5.5 at five times their real fill there. Antigravity's two usage pools also decide which models count as "Claude and GPT" in two different ways, so the strip and the low-quota warning can disagree. Separately, each Codex tab's telemetry read lists and stats every rollout file Codex has ever written, so it gets slower the longer Codex is used.

## What Changes

- Antigravity tabs running a Claude model use the same context-window rule as Claude Code tabs: 1M for current models, 200k only for older models, and 1M whenever usage is already past 200k.
- Antigravity tabs running a GPT model keep 200k, except that usage past 200k shows a 1M window instead of a fill over 100%.
- The usage strip and the low-quota warning use one rule to put an Antigravity model in the "Claude and GPT" pool: its id contains `claude` or `gpt`.
- Finding a Codex session's transcript remembers the file it found and searches day folders newest first by file name. It reads first lines only when no file name matches. The session it finds does not change.
- The session HUD spec's Claude example is updated to the 1M window, matching the Claude fix already made.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `session-hud`: context windows for Antigravity's Claude and GPT models, and the Claude example updated to 1M.
- `agent-usage`: Antigravity models are assigned to a pool by one rule, the same everywhere limits are shown or checked.

## Impact

- `src-tauri/src/telemetry.rs`: the Antigravity window choice reuses the Claude window rule.
- `src-tauri/src/usage.rs`: `headline_limits` and `low_limits` share one pool helper.
- `src-tauri/src/agents.rs`: `codex_transcript_file` gets a cache and searches newest first. `latest_codex` (the picker) is unchanged.
- Nothing changes in the frontend, saved state or settings.
