# Design

## Context

See proposal.md for the why. The current state:

- **Telemetry**: `main.rs` starts a new thread for every status update that carries a session id or ends a turn. Once a tab has a session id, every update for it carries the id (`status.rs`, `report`), so reads for one tab can overlap and their `tab-telemetry` events can arrive in any order. Nothing triggers a read while a turn is running. `PostToolUse` events already arrive on the hook pipe (`hooks.rs`), but they change no status (Running to Running), so they are dropped.
- **Transcript lookup is cheap**: the Claude path is built from the folder and id, and the Codex lookup is cached by `antigravity-windows-and-transcript-lookup`. One read is a `stat`, a tail of 64 KB (512 KB at most) and a backward line scan, well under a millisecond with a warm cache.
- **Usage timer**: `Usage::refresh` calls `Source::installed(agent)` for each agent before checking whether a fetch is due. `installed` runs `find_program`, which stats `<dir>/<name>.{com,exe,bat,cmd}` for each PATH folder, under the usage mutex, every 15 s.
- **Status ticker**: wakes every 250 ms for good. `Tracker::tick` can only change a tab that is Running and has a steady run, which means a Codex, Antigravity or shell tab. Claude tabs never qualify.
- **Shift+Enter**: xterm.js encodes Enter and Shift+Enter alike as `\r`. `clipboardKey` in `terminals.ts` returns early unless Ctrl is held, so Shift+Enter reaches the program as a submit. Between xterm and the program, ConPTY turns input bytes back into console key events.

## Goals / Non-Goals

**Goals:**
- One telemetry reader per tab at a time, with readings applied in order.
- Live context fill for Claude and Codex driven by hook events, with a cheap fallback for Antigravity.
- No disk or CPU work while idle beyond what the user can see.

**Non-Goals:**
- File-system watching of the agents' transcript folders.
- Changing the parsers or window rules in `telemetry.rs`.
- Shift+Enter in shell tabs, or other modified keys (Ctrl+Enter, Alt+Enter).
- Changing the usage refresh intervals or the `agent-usage` spec.

## Decisions

### Telemetry: one coalescing worker, refreshed by hooks with a poll as fallback

```
  status update (turn ends / new id) --+
  hook PostToolUse(/Failure)  ---------+--> worker.touch(tab)
  every 10 s, for Running tabs --------+          |
                                                  v
                                   dirty set (dedupes repeat touches)
                                                  |
                                   one worker thread drains it:
                                     resolve file, stat
                                     (len, mtime) == last seen? -> skip
                                     else read tail, emit tab-telemetry,
                                          remember (len, mtime)
```

- A single long-lived worker thread owns a `HashSet` of dirty tabs and a map from tab to `(file, len, mtime)`. It waits on a condvar. Since one thread does every read, a tab can't have two reads in flight, and its events are emitted in the order they were read.
- **Hook trigger**: the pipe callback in `main.rs` already receives every `HookEvent`. After `statuses.hook(&event)`, it calls `touch(tab)` for `PostToolUse` and `PostToolUseFailure`. This keeps `Tracker` free of telemetry concerns. The existing status-update trigger stays and also calls `touch`.
- **Throttle**: a touch within 3 s of the last read of that tab is held, not dropped, and read once the 3 s are up. A burst of fast tool calls then costs one read, and the last state is still read.
- **Fallback poll**: the worker also wakes every 10 s and touches each tab whose last known status is Running. It learns statuses from the same status-update callback. With the `(len, mtime)` skip, a quiet tab costs one `stat` per 10 s.
- **Alternatives**: a file watcher (`notify` / ReadDirectoryChangesW) gives instant updates for every agent, but it adds a dependency, watcher lifecycle code, and has to cope with Antigravity's per-conversation folders. Rejected as more than the need. Polling alone (A) would work but lags up to 10 s for Claude, where the hooks already give exact timing.

### Usage timer: check due first, cache program paths

- In `refresh`, move the `running`/`stopped`/`recent` checks ahead of `installed(agent)`. `installed` then runs at most once per agent per refresh interval.
- `Clis` keeps a `Mutex<HashMap<Agent, PathBuf>>`. `program(agent)` returns the cached path when the file still exists (one `stat`), otherwise searches PATH again. A failed `fetch` drops that entry, so an agent that was reinstalled or moved is found on the next attempt.
- An agent found not installed is not cached as missing. It is searched for again at the next due refresh (every 10 minutes, or when the picker opens), so installing an agent while the app runs still works.

### Status ticker: sleep until a tab can go quiet

- `Statuses` gains a condvar. The ticker loop waits on it while no tab is Running with a steady run. `output()` and any `set` into Running notify it.
- `Tracker` exposes `can_go_quiet() -> bool`, which is the same filter `tick` uses without the time check, so the two can't drift apart.
- Alternative: keep ticking and only skip work inside `tick`. That's simpler, but the thread still wakes 4 times a second. Rejected.

### Shift+Enter: per-agent sequence from the key handler

- `Terminals.start(tab)` takes the tab's agent (the deck already knows it) and stores it on the `View`. The custom key handler checks for a keydown with Shift+Enter and no Ctrl, Alt or Meta. For Claude, Codex and Antigravity tabs it calls `handlers.input(tab, seq)`, calls `preventDefault()` and returns false, so xterm sends nothing itself. Shell tabs keep the default.
- Mapping, confirmed by task 1.1. Each agent ran in the app's own ConPTY terminal. The probe typed `first`, the sequence, then `second`, and read the screen and hook events:

  | Agent | `\x1b\r` (Esc, CR) | `\n` (Ctrl+J) | Used |
  |---|---|---|---|
  | Claude Code v2.1.332 | new line, no `UserPromptSubmit` | not tried | `\x1b\r` |
  | Codex | new line | ignored: `second` lands on the same line | `\x1b\r` |
  | Antigravity | new line (input box grows by a row) | new line | `\x1b\r` |

- One sequence, `\x1b\r`, works for all three, so the mapping is "agent tab: `\x1b\r`, shell: none". It is still a per-agent function, so a future agent that differs costs one line.
- The mapping lives in one exported function, so a unit test can cover it without a terminal.

### Dropped files

- The window keeps `dragDropEnabled: false`, because the rail's HTML drag and drop needs it on Windows. As a result, the page gets dropped files as `File` objects with no path.
- When files are dropped over `.stage` while no dialog is open, the page calls `chrome.webview.postMessageWithAdditionalObjects(JSON.stringify({ agentDeckDrop: tab }), files)` (`src/lib/dropped.ts`). The message must be a string. wry's own handler reads messages with `TryGetWebMessageAsString`, which fails on anything else, and WebView2 may then call no later handler, ours included. The first build sent an object, and a real drop typed nothing. Tauri takes the string for a malformed command and only logs that in the console. Our handler never returns a failure, for the same reason.
- `dropped.rs` adds a second `WebMessageReceived` handler through `WebviewWindow::with_webview`. It reads the message as JSON and handles only the drop message. For that message it casts each additional object to `ICoreWebView2File` and reads its `Path`, then emits `files-dropped { tab, paths }`.
- The page quotes each path that has whitespace, joins the paths with spaces (`dropText`), and types them with xterm's `paste`. A program that turned on bracketed paste therefore sees a paste. This is how Claude Code recognises a dropped image path.
- Everywhere else, a drop is still cancelled with `dropEffect = 'none'`, so a file never replaces the app.
- Alternative: turn on Tauri's native file drop and rewrite rail dragging with pointer events. Rejected: it would rework well-tested rail behaviour to gain something this approach already does. Doing it on every platform only matters if the app leaves Windows.

## Risks / Trade-offs

- [ConPTY rewrites the sequence so that it submits anyway] → The first task tests each agent in the real app before the handler is wired in. The mapping is data, so a correction is one line.
- [An agent version changes how it reads the sequence] → The mapping is per agent and covered by a test. Worst case, Shift+Enter submits, which is the current behavior.
- [A hook event arrives before the agent has flushed the transcript line] → The 10 s poll catches up. The `(len, mtime)` skip doesn't hide this case, because the later flush changes both.
- [The worker thread panics] → Each read is wrapped so that a panic is logged and the worker continues. Telemetry is informational only.
- [A cached program path goes stale] → One `stat` per due refresh catches deletion, and a failed fetch drops the cache entry.
- [The ticker misses a wake-up and a quiet tab stays Running] → The condvar wait uses the same mutex as `change()`, and the wait condition is re-checked on every wake. There's also a 5 s timeout on the wait as a safety net, which costs nothing measurable.

## Migration Plan

None. No saved state or settings change. Rolling back is a revert.

