# Proposal

## Why

The HUD's context meter moves only when a turn ends, so during a long agentic turn it can sit far behind the real fill. Meanwhile, the app does background work for nothing while idle: the usage timer searches the whole PATH every 15 seconds, and the status ticker wakes four times a second even when no tab can change. Separately, Shift+Enter in an agent tab sends the message instead of starting a new line. Users expect a new line, since that is what the agents do in Windows Terminal once they are set up.

## What Changes

- The context meter also refreshes while a turn is running. It refreshes after each tool call the agent reports (`PostToolUse`), and a slow check every 10 seconds covers agents that report nothing. Each check reads the transcript only if it has changed.
- Telemetry reads for a tab are coalesced: one read runs at a time per tab, and results can no longer arrive out of order.
- The usage timer looks for an agent's program only when that agent's fetch is due, and it remembers where the program was found until a fetch fails.
- The status ticker runs only while a tab exists whose turn it can end (a Codex or Antigravity tab that is Running). Otherwise it sleeps.
- Shift+Enter in a Claude Code, Codex or Antigravity tab inserts a new line instead of sending. Shell tabs are unchanged.
- Files dropped from Explorer onto a terminal have their paths typed in, as in Windows Terminal, with quotes around any path that has a space. The page hands the files to WebView2, and WebView2's host reads the paths, so the rail's drag and drop keeps working.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `session-hud`: context usage also refreshes during a running turn, not only at turn completion. This builds on the same requirement as modified by `antigravity-windows-and-transcript-lookup`, which should be archived first.
- `terminal-sessions`: Shift+Enter inserts a new line in agent tabs, and dropped files type their paths.

## Impact

- `src-tauri/src/main.rs`: telemetry reads go through one coalescing worker instead of a thread per status update. The hook pipe callback also notifies that worker.
- `src-tauri/src/telemetry.rs` (or a new small module): the worker, the per-tab "last seen length and modified time" skip, and the 10-second check of Running tabs.
- `src-tauri/src/status.rs`: the ticker sleeps when no tab can go quiet.
- `src-tauri/src/usage.rs`: `refresh` checks whether a fetch is due before checking `installed`, and the program path is cached.
- `src/lib/terminals.ts`: Shift+Enter key handling, which needs each tab's agent.
- `src-tauri/src/dropped.rs` (new), `src/lib/dropped.ts` (new) and `src/App.svelte`: dropped files. `webview2-com` and `windows-core` become direct dependencies, at the versions Tauri already uses.
- No change to saved state, settings or the usage spec's behavior.
