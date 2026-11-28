# Design

## Context

The repository is empty apart from a LICENSE. The behaviour to carry over lives in the PowerShell launcher beside the `graphql-react` repos (`ai-launcher.ps1`, `ai-launcher.extras.ps1`, `ai-launcher.actions.json`, `ai-launcher.bat`). It covers launch flags per agent, model and effort lists, finding the last session per folder, usage fetches that call no model, the low-quota check and the best-agent pick, git repo scanning and project actions.

Constraints on the PC:

- Windows 11, Node 24.22.3 and WebView2 158 are present. Rust and the Visual Studio C++ Build Tools are not.
- Several agents often run at once and have filled the 31 GB of RAM before, so the app's own footprint matters.
- The user's own sessions run in Windows Terminal. Testing must never open `wt` windows or panes, which crashed the user's windows before. Test in-process and headless. Open the real app window only with the user's go-ahead.

CLI facts checked on 2026-11-27:

- `claude`: `--session-id <uuid>`, `--resume <id>`, `--settings <file-or-json>`, which adds to the user's settings rather than replacing them.
- `codex`: `codex resume <SESSION_ID>`, and `-c key=value` overrides such as `notify`.
- `agy`: `--conversation <id>` and `--settings` (a JSON object for this session only). It has no documented hook events.

## Goals / Non-Goals

**Goals:**
- Keep the app's own memory small. Targets: under about 250 MB with no tabs open, and under about 30 MB per terminal tab at the default scrollback.
- Guarantee at the operating-system level that no process from a tab outlives the app.
- Make restore exact: each tab resumes its own conversation, not "the newest in this folder".

**Non-Goals:**
- Reading or rendering the agents' transcripts in the app.
- Changing any file the CLIs own.
- Replacing the launcher on disk. It keeps working.

## Decisions

### Tauri 2 with a Rust backend, and a Svelte 5 + TypeScript frontend on xterm.js
Tauri draws its window with the WebView2 already on the PC, so the app ships small and adds no Chromium of its own. The Rust side owns everything that touches processes. Svelte compiles to small code and suits a reactive rail with drag and drop. The terminals are xterm.js.
- *Alternatives:* Electron + node-pty is all TypeScript but bundles Chromium and is heavier at idle. It probably still needs the C++ build tools for node-pty. The user chose Tauri. For the frontend, plain TypeScript would work but needs hand-written state syncing for the rail. React is heavier for no gain here.

### Terminals through `portable-pty` (ConPTY)
Each tab is a ConPTY child started with the tab's folder, an environment carrying `AGENT_DECK_TAB=<tab id>` and `AGENT_DECK_PIPE=<pipe name>`, and the agent's command line.
- A reader thread per tab batches output, flushing about every 8 ms or at 64 KB, and sends it to the frontend over a Tauri `Channel` as bytes.
- Input and resize go the other way through commands.
- `portable-pty` creates the console with `PSEUDOCONSOLE_INHERIT_CURSOR`, so the console's first output is a cursor position request (`ESC[6n`), and the program does not run until that request is answered. The backend answers it (top left) and leaves it out of the output, so a tab starts before its xterm exists, and xterm never sees that request.
- When the program exits, the console is closed once its output has been quiet for 100 ms (at most 2 s), so its last lines are not lost. Closing the console ends the reader, and the exit is reported after the last output.
- Shell tabs run `cmd /d /c %AGENT_DECK_COMMAND%` with the action in that variable. cmd expands it before parsing, so `&&` and quotes in an action work. Passing the action as an argument would not, because the Windows argument quoting turns `"` into `\"`, which cmd does not understand.

### One xterm per tab, with WebGL only on the visible one
Hidden tabs keep their xterm so their buffer stays up to date. Only the visible tab has the WebGL renderer attached; the others drop to no renderer while hidden. The reason is that browsers allow about 16 WebGL contexts per page, and each one costs GPU memory. Scrollback comes from settings and defaults to 5,000 lines.

### A job object holds every child process
At startup the app creates a job object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` and assigns its own process to it. From then on, every process it starts, and everything those start, inherits the job: ConPTY's console host, the agents, their tools, the usage fetches and the hook helper. When the app process ends for any reason, Windows ends all of them.
- This is what fulfils "programs never outlive the app".
- *Alternative:* assigning each child after it has spawned leaves a window in which grandchildren escape the job.

### Boot sweep as a safety net
For each running tab, the state file records the root child's process id, creation time and image name. On launch, before starting anything:
1. For each record, open the process. Skip it unless the creation time and image name both match.
2. Then end it and its descendants, found from a process snapshot by parent id, keeping only descendants created after their parent. Once a parent has been ended, a child must also have been created before that, so a reused parent id pulls in nothing. The tree is ended top down, then snapshotted again for children started in the meantime.

The record is the `process` field of each entry in the state's `tabs`: `{ "pid": 1234, "created": <FILETIME ticks>, "image": "codex.exe" }` (`procs::ProcessIdentity`). The sweep reads only that field, so it works before the rest of the state is parsed.

The match on creation time protects reused process ids and anything started outside the app. This only matters if a process escaped the job, which should not happen, but it is cheap.

### How an exit is classified
Each tab has a `stopping` flag that the app sets before it ends a program itself (when the app closes, a tab is closed, or a session is started again).

| Exit | Counts as | Restored next launch? |
|---|---|---|
| Flag set | stopped by the app | yes, unless the tab was closed |
| No flag, exit code 0 | ended by the user | no |
| No flag, any other code | failed | yes |

On app close, every tab is flagged, the state is saved with all of them still marked to restore, and then the programs are ended. A crash never reaches that code: the job ends the programs, and the saved state still says restore, which is the right outcome.

### Session ids per agent
- **Claude Code:** the app creates a UUID and starts with `--session-id <uuid>`. Claude's hooks report the current `session_id`, including after `/clear` starts a new one, and the app updates the tab when it changes. On restore it uses `--resume <id>` if `~/.claude/projects/<mangled folder>/<id>.jsonl` exists. Otherwise it starts fresh with a new `--session-id`.
- **Codex:** started with `-c notify=['<hook helper>','codex','<tab id>']` (TOML literal strings, so the path keeps its backslashes). Codex's turn-complete notice carries the session (thread) id, and doubles as Codex's finished status. On restore: `codex resume <id>`.
  - Checked 2026-11-27 with codex-cli 0.172.0 (task 4.5, `agents::tests::real_codex_notice_carries_the_session_id`). After the first turn, `deck-hook` sent `{"agent":"codex","event":"agent-turn-complete","sessionId":"01a21ea4-…"}`, and that id is the one in the session's rollout file name and first line. `deck-hook` reads `thread-id`, or else `thread_id`, `session-id` or `session_id`.
  - The notice is therefore the discovery path. Each notice brings the current id, which also follows `/new`.
  - If a notice ever has no id, the app falls back to `~/.codex/sessions/**/rollout-*.jsonl`. It takes the first session, by the start time in the file's first line, that has this tab's folder as its `cwd` and started at or after the tab started, ignoring sessions already claimed by another tab.
  - *Why the first and not the newest:* Codex stamps its session with the time it starts, which is about when the tab starts, but writes the file only at the first prompt. With two tabs in one folder, the earlier tab has the earlier session, whichever tab asks first. "Newest" would give the earlier tab the later tab's session whenever both exist. A session started later in the same tab (`/new`) is not found this way. It needs Codex's notice.
- **Antigravity:** the app reads `~/.gemini/antigravity-cli/cache/last_conversations.json` for the tab's folder after output first goes quiet. On restore: `agy --conversation <id>`.

Launch flags per agent come from settings. They default to the launcher's values: Claude `--permission-mode auto`; Codex `--approve-for-me`; Antigravity `--mode auto --dangerously-skip-permissions`.

### Status events through a small hook helper and a named pipe
`deck-hook.exe` is a tiny second binary in the Rust workspace. It reads the event, from stdin for Claude or as an argument for Codex, writes one JSON line `{tab, agent, event, sessionId}` to `\\.\pipe\agent-deck-<per-run random>`, and exits. For Claude, the tab comes from `AGENT_DECK_TAB`, and the line also has `detail` (the notification type, the session start's source or the tool's name) and `agentId` (set for a subagent), where the event has them. The helper prints nothing and always exits with 0, because Claude Code adds a hook's output to its context.

The pipe server takes one connection at a time, in order, and creates the next pipe instance before it reads, so events are handled in the order the helpers connected. It reads one line per connection and refuses remote clients. With Windows' default security, other users cannot write to it.

For Claude, the app writes `%APPDATA%\agent-deck\run\claude-hooks.json` on each launch. Each Claude tab starts with `--settings <that file>`. Every hook runs the helper directly (`command` plus `args`, no shell) with a 5 s limit.

| Hook | Tab status |
|---|---|
| `SessionStart` (not `compact`) | finished: it is at its prompt |
| `UserPromptSubmit` | running |
| `PermissionRequest`; `PreToolUse` for `AskUserQuestion` and `ExitPlanMode` | waiting for you |
| `Notification`: `permission_prompt`, `elicitation_dialog`, `elicitation_url_dialog`, `agent_needs_input` | waiting for you |
| `Notification`: `idle_prompt` | waiting for you, unless finished |
| `PostToolUse`, `PostToolUseFailure` | running. While waiting, only from the one that asked; a subagent after the turn ended changes nothing |
| `Stop`, `StopFailure` | finished |
| `SessionEnd` | no change (the exit decides) |

- `Notification` alone is too slow for "waiting within a second": the permission one comes about 6 s after the prompt. `PermissionRequest` comes at once. Without `PostToolUse` nothing would lead back to running after an answer.
- Checked 2026-11-27 with Claude Code 2.1.332 (task 5.3, `agents::tests::real_claude_reports_through_the_hooks_and_leaves_settings_alone`): `SessionStart`, `UserPromptSubmit`, `PermissionRequest`, `PostToolUse` and `Stop` arrive with these meanings, `/clear` reports the new session id, and the user's `settings.json` and the repo's `.claude/` files are unchanged.
- **Known gaps**, from there being no event for these moments. The live test covered none of them:
  - After the user allows a tool, the tab shows waiting until the tool ends.
  - An interrupted turn (Esc) sends no `Stop` (Claude Code's docs). The tab shows running until `idle_prompt`, expected about a minute later; whether it follows an interrupt is untested.
  - While Claude Code asks whether to trust a new folder, we expect no hook to have run, so the tab would show starting.
- Because `--settings` adds to the user's settings, the user's own hooks keep running, including the model-advice hook in `js-fps`.
- *Alternative:* re-entering the main exe with a flag. The single-instance plugin would intercept that, and it starts slower.
- Tauri bundles every binary of the package, so the installer puts `deck-hook.exe` beside `agent-deck.exe`, and the app finds it there. There is no `externalBin` sidecar entry: it requires the helper to exist before the build that makes it, so `cargo build` fails.

Agents without events (Antigravity, shell tabs, and Codex while it is working) use the output-quiet rule from the spec: 5 seconds of quiet after at least 1 second of steady output. In detail (`status.rs`):
- A starting tab is running from its first output.
- Output with no gap over 1.5 s is one steady run. A finished tab is running again only once a run lasts 1 s, so a redraw after a resize does not count.
- A running tab is finished 5 s after its last output.
- Codex's notice finishes the tab at once and starts a new run.

The status machine runs in the backend. `session_start` follows the tab's output and exit by its agent; each start gets a number, so a replaced program's late output and exit are ignored. Changes go to the frontend as `tab-status` events `{tab, status, marked, sessionId}`. The frontend says which tab it shows with `tab_opened`. A tab counts as visible only if it is that tab and the window has the focus. A tab that changes to waiting or finished while not visible is marked until it becomes visible, and the taskbar button flashes if the window is unfocused.

### State, settings and actions on disk
Everything lives under `%APPDATA%\agent-deck\`.
- `state.json` holds groups, tabs and the active tab. It is written 250 ms after the last change, and at the latest 750 ms after the first unwritten one, so a stream of changes cannot put the save off past the one second a crash may lose. It goes first to `state.json.tmp`, is flushed to disk, then swapped in with `ReplaceFileW`, so a reader never sees half a file.
- `settings.json` holds the root folder (default `%USERPROFILE%\Documents\Git\graphql-react`), the actions file (default the launcher's `ai-launcher.actions.json`), the flags per agent, the program per agent (`programs`, default the agent's own CLI on the `PATH`; the restore test sets stand-ins), the low-quota threshold (90) and the scrollback (5000). Fields left out keep their defaults.
- `usage.json` holds the last fetched limits (`usage::SavedUsage`, keyed by agent).

All three are saved the same way (`state::Saver`) and read with `state::load`. A missing file gives the defaults (or a complete `.tmp` left by a failed swap). A file that does not parse is copied to `<name>.broken` before the defaults are used, so a later save cannot destroy it.

In `state.json` the rail order is the order of `groups`, then, inside a group, the order of `tabs`. A group keeps its `repo` apart from its `name`, so renaming it does not stop that repo's new tabs joining it. A tab keeps `restore` (false once the user ended it), `sessionId`, `command` (shell tabs) and `process`.

The state, the restore plan and exit classification are plain Rust functions with no processes, so they can be unit-tested. The restore plan drops the tabs with `restore` false, keeps all groups, and asks a given function whether a saved session id still has a conversation. If the last visible tab was dropped, its next neighbour in the rail takes its place, or else the one before it.

### Restore runs one session at a time
On launch: sweep, then load the state, then build a plan (pure function), then show all tabs as starting, then start them in order, last-visible first. Each next start waits until the previous program has printed something or 1.5 s has passed.
- *Alternative:* start a background tab only when it is first viewed. That uses less memory but means a tab isn't running when the user expects it to be. One at a time keeps them all running without a spike.

### Usage fetches are ported from the launcher
The fetches run as plain child processes (not in a terminal), each with a timeout:
- `claude -p "/usage" --output-format json --no-session-persistence --strict-mcp-config`, with the launcher's text parsing.
- `codex app-server` over stdio JSON-RPC (`initialize`, then `account/rateLimits/read`).
- `agy -p "/usage" --output-format json --print-timeout 25s`.

Model lists: Claude has a fixed list (fable, opus, sonnet, haiku) with its efforts. Codex comes from `~/.codex/models_cache.json` (visibility `list`, with efforts per model). Antigravity comes from `agy models`. Low-quota and best-agent rules come from `Get-LowLimits`, `Get-Alternative` and `Get-BestAgent`.

- The fetches run in `%APPDATA%\agent-deck\run`, which is no repo, with a 30 s timeout, and are ended with their process tree. A hidden test copy fetches nothing.
- A CLI that does not recognise `/usage` takes it as a prompt, which calls a model (seen on 2026-11-27, when Git Bash rewrote the argument into a path). If a reply shows a model turn (`num_turns` above 0), that agent is not asked again until the next launch.
- The page gets the limits from the `usage_state` command and `usage-changed` events (passed resets already at 0%), calls `usage_picker_opened` when the picker opens, and asks `usage_advice(agent, model)` and `agent_options` for the picker. Antigravity's models are empty until `agy models` has answered.
- Parsing, models and rules are compared with the launcher's own functions on the same inputs (`src-tauri/tests/fixtures/launcher/generate.ps1`). Carried over as the launcher behaves:
  - A model's own weekly limit counts only if the model's name appears in its label, so a default model such as `opus[1m]` or a full model id matches none.
  - A Codex model that is not listed, or has no list of efforts, offers no effort. The usual four are offered only for an empty list.

### Single instance
`tauri-plugin-single-instance` brings the existing window forward when the app is started a second time. That copy exits before it creates the job, sweeps or reads state. To get that order, the plugin is registered first, and the job and the sweep run in the setup of a small `startup` plugin registered after it (Tauri sets plugins up in order, before any window exists).

For headless tests, a debug build started with `AGENT_DECK_TEST_HIDDEN` set keeps its window hidden, appends `.test` to its identifier (so it never meets the user's running copy) and reports progress on stderr. Release builds ignore the variable.

### Shortcuts
- Ctrl+Tab and Ctrl+Shift+Tab: next and previous tab.
- Ctrl+Shift+T: new tab.
- Ctrl+Shift+W: close tab.

The app handles these before xterm sees them. The agent CLIs do not use these combinations.

Copy and paste work as in Windows Terminal: Ctrl+V and Ctrl+Shift+V paste, Ctrl+C copies when text is selected and interrupts otherwise, and Ctrl+Shift+C copies.

### The page
- `src/lib/components/Picker.svelte` is the new-tab picker ("The picker").
- `src/lib/rail.ts` is the rail model, as pure functions. `src/lib/deck.svelte.ts` holds the app's state and the user's actions, `src/lib/terminals.ts` the xterms, and `src/lib/backend.ts` every IPC call.
- The rail can be hidden to a narrow strip, which still shows the most urgent status. This is not saved.
- Dragging in the rail is HTML drag and drop. On Windows it works in a Tauri window only with `dragDropEnabled: false`. With that off, the page itself refuses dropped files, which would otherwise open in place of the app.
- A switch of tabs gives up the hidden tab's WebGL context (`WEBGL_lose_context`), because the addon alone leaves it to the garbage collector.

### The picker
- It opens from the new-tab button, the shortcut, or "New tab" in the menu of a group that has a repo. It starts at that group's repo, or else the visible tab's group's, or else the first repo listed.
- Repos are the folders directly under the root that hold a `.git` folder or file, then the root itself (`repos.rs`). "Browse…" uses `tauri-plugin-dialog`.
- The suggested agent is chosen as the picker opens (`best` from `usage_advice`, else the first installed). Later limits move the "suggested" mark, not the choice.
- A new conversation is the default. The one offered to resume is the folder's last by the agent's own files: Claude Code's newest transcript in the folder's project directory, the Codex rollout for that `cwd` written last (subagents' passed over), or Antigravity's entry in `last_conversations.json`, dated by its `history.jsonl`. It is not checked against the open tabs.
- Enter pressed before the picker has its answers starts the tab once they are in. If a low-quota warning then appears, nothing starts until the user asks again.
- Project actions come only from the actions file, keyed by the folder's name, not from `package.json`. Picking one starts it at once.

### Between the page and the backend
The types are in `src/lib/types.ts`. The backend has `app_load`, `state_save`, `session_start`, `terminal_write`, `terminal_resize`, `terminal_stop`, `tab_opened`, `usage_state`, `usage_picker_opened`, `usage_advice`, `agent_options`, `list_repos`, `project_actions`, `last_conversation`, the dialog plugin's `open`, and the `tab-status` and `usage-changed` events. The first three are in `sessions.rs`, which holds the state while the app runs and saves every change to it.

| Call | What it does |
|---|---|
| `app_load()` → `{ state, starts, settings: { scrollback, lowQuota } }` | Builds the restore plan of the state, keeps and saves the plan's state, and returns it with `starts`, the ids of the tabs to start in order. If the saved state could not be read, it fails, and the app saves nothing so the file is never written over. After a page reload the plan is of the running state, so each session is started again. |
| `state_save({ state })` | Sent on every change to the rail. `state` is `{ groups, tabs, activeTab }`, with the tab fields the page owns: `id`, `group`, `agent`, `folder`, `title`, `model`, `effort`, `command`. The backend keeps `sessionId`, `restore` and `process` for the ids that remain, and drops the other tabs (`State::with_page_rail`). |
| `session_start({ tab, fresh, resume, size, output, events })` | Starts or restarts a tab's session: it builds the command line (`agents::launch`, with the program from `settings.programs` if set) from the tab and the conversation `resume` if given (picked for a new tab, which has none saved), else its saved session id if the agent still has it, or a new conversation when `fresh`. It saves the tab as one to restore with the id it starts with, starts the terminal, follows its status, and records its process. It takes the whole tab, so that a new tab need not be saved first. |
| `{ "kind": "resumeFailed" }` on `events` | The agent says the saved conversation does not exist. The page then offers to start fresh or close the tab. **Nothing detects this yet.** |

- Each start of a tab has a number, and only the latest start's exit is recorded (`Tab::record_exit`), so a replaced program's exit does not clear the new one's process record.
- A `tab-status` update with a session id saves it as the tab's. One that says finished with no id makes the backend look for the conversation in the agent's files, on a thread of its own: Antigravity's `last_conversations.json`, or for Codex the rollout fallback, leaving out the ids other tabs of that agent have.
- The page calls `session_start` for the ids in `starts` one after another. Each next call waits until the previous program has printed something, has ended, or 1.5 s have passed (`RESTORE_PACE_MS` in `deck.svelte.ts`).
- On the app's `RunEvent::Exit` (`main.rs`, `close`), the backend stops recording exits, writes the state at once with every running session still to restore, and then ends every program. A forced kill never gets there; the job ends the programs and the last save still says restore.

### Layout
```
agent-deck/
  src/                 Svelte frontend (rail, picker, terminal view, usage strip)
  src-tauri/
    src/main.rs        app setup, job object, single instance
    src/pty.rs         terminals and output batching
    src/procs.rs       job, sweep, process identity
    src/state.rs       state, settings, atomic save, restore plan, exit classes
    src/sessions.rs    the running state, app_load, state_save, session_start, close
    src/agents.rs      command lines, session ids, model lists
    src/usage.rs       limit fetches and parsing
    src/repos.rs       repos under the root, project actions
    src/hooks.rs       pipe server, Claude hook settings file
    src/status.rs      tab status machine
    src/bin/deck-hook.rs
  docs/manual-checks.md  checks that need the real window
```

### Testing without visible windows
- **Rust:** `cargo test`. Covers the pure logic; terminal tests that run `cmd /c` and `powershell -NoProfile` commands in-process; and process tests that start `ping -n 30 127.0.0.1` children to check the sweep, the creation-time match and that the job ends them all. The job test runs inside a throwaway child test process, so the test runner itself is never put in a job.
- **The built app:** `tests/single_instance.rs` and `tests/restore.rs` start the debug exe hidden (`AGENT_DECK_TEST_HIDDEN`) with a temporary `APPDATA`, WebView2 folder and (for restore) `USERPROFILE`. The restore test needs the page inside the exe, so it runs only with `--features custom-protocol` after `vite build` (`npm run test:restore`). Its stand-in agents are batch files set in `settings.programs`.
- **Frontend:** Vitest for the rail model (group edits, ordering, status summary), plus headless Playwright against the Vite dev server with Tauri's IPC mocked (`@tauri-apps/api/mocks`).
- Nothing opens a window. Checks that need the real window go in `docs/manual-checks.md` and run only when the user agrees.

## Risks / Trade-offs

- **A program an agent opens also joins the job**, so it closes with the app. The likely case is a browser opened for a sign-in when no browser was already running. → Accept for v1 and note it in `docs/manual-checks.md`. A later fix could start such programs outside the job.
- **Two Antigravity tabs in the same folder** share one entry in `last_conversations.json`. → The second one to claim it gets no session id and starts fresh on restore. The tab says so.
- **Codex's notice might lack a session id.** → Checked in task 4.5: it carries one (codex-cli 0.172.0). The rollout file match stays as a fallback in case a later Codex version drops it.
- **Claude Ctrl+C-twice exits with 0**, so it counts as ended by the user. → That matches the intent (the user chose to quit).
- **ConPTY on Windows can be slow with very large output bursts.** → Batch output and cap each send. Measure with a 10 MB `type` in a test.
- **Ending agents while they are mid-tool on app close** can leave a half-written file in a repo. → This is the same as closing a terminal window today. Document it in `docs/manual-checks.md`. A graceful Ctrl+C first is a possible later improvement.
- **The toolchain install needs admin** and several GB. → It is task 1 and the user does it. Nothing else can start before it.
- **WebView2 memory grows** with many xterms. → Bounded scrollback, WebGL on the visible tab only, and a memory check in the integration tasks.

## Migration Plan

Nothing to migrate. The launcher stays usable. To roll back, uninstall the app; it writes only to `%APPDATA%\agent-deck\`.
