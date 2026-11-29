# Design

## Context

See proposal.md, "Why". The current code:

- `telemetry.rs` `parse_antigravity_tail` gives `POOL_200K_WINDOW` to any model containing `claude` or `gpt`, and 1M to the rest. Claude Code tabs already use `claude_window` / `is_legacy_200k_model`. Antigravity's Claude ids carry an effort suffix (`claude-opus-5-5-high`), which `is_legacy_200k_model` already handles: it reads family, major and minor, and ignores the rest.
- `usage.rs` `headline_limits` checks `contains("claude") || contains("gpt")`, while `low_limits` checks `starts_with`.
- `agents.rs` `codex_transcript_file` calls `rollout_files(sessions, 0)`, which lists every day folder since the first and stats every file. It then sorts by modified time and looks for a file name containing the id. Only if none matches does it read first lines. It runs on every Codex telemetry read.

## Goals / Non-Goals

**Goals:**
- Pick one window rule for Claude models, whichever agent runs them.
- Pick one pool rule for Antigravity models.
- Make a repeat Codex lookup cost one `is_file` check, and a first lookup stop at the first day folder that holds the file.

**Non-Goals:**
- Real windows for GPT models in Antigravity. Neither the transcript nor `agy models` gives a window, so 200k stays (with the past-200k rule).
- The picker's `latest_codex` and the Claude projects fallback scan. They have the same growth problem but are separate lookups, left for later.
- Persisting the cache across restarts.

## Decisions

**Share the Claude rule rather than copy it.** `parse_antigravity_tail` calls `claude_window(Some(model), None, used)` for models containing `claude`. GPT models get a small `pool_window(used)`: 200k, or 1M when usage is past 200k. Copying the version table into a second place was rejected, since that is how the first bug happened.

**`contains`, not `starts_with`, for pools.** A shared `fn other_pool(model: &str) -> bool` (lowercase, `contains("claude") || contains("gpt")`) is used by both `headline_limits` and `low_limits`. `contains` already decides the strip, so the strip doesn't change. Only the low-quota warning changes, and only for ids with a prefix. `starts_with` was rejected because it would send prefixed ids to Gemini in both places.

**A process-wide cache of Codex transcript paths.** `static CODEX_FILES: OnceLock<Mutex<HashMap<String, PathBuf>>>` in `agents.rs`, keyed by session id. A hit is used only if `is_file()` still holds; otherwise it is dropped and the search runs again. Ids map to fixed files (Codex never renames a rollout), so nothing ever needs to be dropped while the file exists. Storing the path on `Tab` was rejected: it would change saved state for a value that can be found again.

**Search newest first by name before reading files.**
1. Walk year, month and day folders sorted in descending order. In each day folder, return the first `rollout-*.jsonl` whose name contains the id. Most tabs find their file in today's folder after one `read_dir`.
2. If no name matches, keep today's fallback: read first lines newest first by modified time.

Searching by name first matches the current fast path, so the file found doesn't change. A missing transcript (a fresh tab before Codex writes) still walks every folder, but only lists them, without the stats, sort and first-line reads. Caching a miss was rejected, because the file appears moments later.

## Risks / Trade-offs

- [An Antigravity Claude id the version reader can't parse] → `is_legacy_200k_model` returns false, giving 1M, which is the safer error. The past-200k rule covers the opposite case.
- [The low-quota warning changes for `vendor/claude-…`-style ids] → That is the intended fix, and Antigravity's listed ids today all start with the family name, so nothing changes for them.
- [The cache grows with every Codex session the app sees] → One short entry per session id, and only for the app's lifetime.
