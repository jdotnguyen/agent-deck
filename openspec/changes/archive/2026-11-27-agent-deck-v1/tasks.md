# Tasks

Each group starts with its suggested model and effort. Never open Windows Terminal windows or the real app window to test; see design.md, "Testing without visible windows".

## 1. Toolchain and scaffold

Model: Sonnet, medium. The user runs 1.1 themselves (it needs admin).

- [x] 1.1 User installs Visual Studio 2022 or 2026 (Build Tools or full, "Desktop development with C++" workload) and rustup (stable, `x86_64-pc-windows-msvc`). Verify with `cargo --version`, `rustc --version`, and that `link.exe` is found by `cargo build` on an empty crate
- [x] 1.2 Scaffold Tauri 2 + Svelte 5 + TypeScript + Vite in the repo root, with the layout from design.md. Add `.gitignore` for `target/`, `node_modules/` and `dist/`. Verify `npm run build` and `cargo build --manifest-path src-tauri/Cargo.toml` both succeed without opening a window
- [x] 1.3 Add the `deck-hook` second binary, with no `externalBin` entry (see design.md), and confirm `cargo build` produces both executables and the installer puts them side by side
- [x] 1.4 Add `npm test` (Vitest) and `npm run test:rust` (`cargo test`) scripts and a README stating the build, test and "no visible windows" rules. Verify both commands run with one placeholder test each

## 2. Processes: job object, identity and sweep

Model: Opus, high.

- [x] 2.1 Implement the job object with kill-on-close and assign the app process to it at startup (`procs.rs`). Verify with a test that runs a throwaway child test process, which creates the job and starts a `ping -n 30` grandchild and is then killed; the grandchild must be gone within 2 s
- [x] 2.2 Implement process identity (id, creation time, image name) and tree ending by parent id with the created-after rule. Verify with tests: a matching record ends the process and its child, a record with the wrong creation time leaves the process alone, and a missing process is a no-op
- [x] 2.3 Implement the boot sweep over the records in the saved state, run before anything else starts. Verify with a test that seeds a state file with one live matching record and one stale record

## 3. State, settings and restore plan

Model: Sonnet, high.

- [x] 3.1 Implement the state, settings and usage files under `%APPDATA%\agent-deck\` with debounced atomic saves (temp file + `ReplaceFileW`). Verify with tests for round-trip, debounce, and a truncated temp file leaving the last good state readable
- [x] 3.2 Implement exit classification (stopped by app, ended by user, failed) and the restore plan as pure functions, matching the table in design.md and every scenario in `specs/session-restore`. Verify with a table-driven test, one case per scenario
- [x] 3.3 Implement single instance with `tauri-plugin-single-instance` so the second copy exits before job, sweep or state. Verify with a test that starts the built exe twice headless (window hidden through an env flag used only by tests) and checks that the second copy exits with no state write

## 4. Terminals and agent launch

Model: Opus, high.

- [x] 4.1 Implement ConPTY tabs with `portable-pty`: start in a folder with the env from design.md, write input, resize, batch output to a Tauri Channel, and report exit with its code. Verify with in-process tests: `cmd /c echo hi` output, `cmd /c exit 3` exit code, the folder, and a resize read back through `powershell -NoProfile -c "$Host.UI.RawUI.WindowSize"`
- [x] 4.2 Measure a 10 MB output burst through the batching and record the time and peak memory in `docs/manual-checks.md`. Verify the test finishes with all bytes delivered
- [x] 4.3 Implement the agent command lines (flags, model, effort, session id, resume) for Claude, Codex and Antigravity, plus shell tabs for project actions (`agents.rs`). Verify with unit tests for each agent's fresh and resume command lines against the CLI facts in design.md
- [x] 4.4 Implement session-id discovery: Claude transcript existence, Codex session-file matching with claimed-file exclusion, Antigravity `last_conversations.json`. Verify with tests on fixture folders shaped like the real ones, including two Codex tabs in one folder
- [x] 4.5 Run one real `codex` session through `deck-hook` in a hidden test terminal and record whether the turn-complete notice carries the session id. Update design.md if it does not, and verify the discovery path the design now names

## 5. Status events

Model: Sonnet, high.

- [x] 5.1 Implement the named-pipe server, the `deck-hook` helper and the generated Claude hooks settings file. Verify with a test that pipes sample Claude hook JSON into `deck-hook` and sees the event arrive on the pipe with the right tab id
- [x] 5.2 Implement the tab status machine (starting, running, waiting, finished, ended, failed) from hook events, the output-quiet rule and exits, with ended and failed final. Verify with unit tests for every scenario in `specs/agent-status`
- [x] 5.3 Run a real `claude` session in a hidden test terminal with the hooks file. Verify the session-id event arrives and that `~/.claude/settings.json` and the repo's `.claude/` files have the same hashes before and after

## 6. Usage limits and model lists

Model: Sonnet, medium.

- [x] 6.1 Port the three usage fetches and their parsing from `ai-launcher.ps1` (`Start-UsageFetch`, `ConvertFrom-ResetText`) into `usage.rs`, with timeouts, the 10-minute refresh and expiry of passed resets. Verify with parser tests on recorded replies from each CLI, plus one live fetch per installed CLI
- [x] 6.2 Port the model and effort lists, the low-limit, alternative and best-agent rules from `ai-launcher.extras.ps1`. Verify with unit tests matching the launcher's results on the same inputs

## 7. Frontend: rail, groups and terminal view

Model: Sonnet, high.

- [x] 7.1 Build the rail model (groups, tabs, ordering, moves, rename, colour, collapse, delete with close, status summary) as plain TypeScript. Verify with Vitest cases for every scenario in `specs/tab-groups`
- [x] 7.2 Build the rail UI with drag and drop, group header menus, tab rename and shortcuts. Verify with headless Playwright against Vite with mocked IPC: create, rename, recolour, drag between groups, collapse showing the waiting mark, and the shortcuts
- [x] 7.3 Build the terminal view: one xterm per tab, WebGL on the visible tab only, fit-to-size sending resize, and the scrollback setting. Verify with headless Playwright and mocked IPC that switching tabs keeps hidden output and that only one WebGL context exists
- [x] 7.4 Show the ended and failed banners with "start again", and the "conversation not found" choice. Verify with Playwright cases on mocked exit and resume-failure events
- [x] 7.5 Build the usage strip with its hover detail. Verify with Playwright against mocked usage, including a stale fetch and a passed reset

## 8. Frontend: new-tab picker

Model: Sonnet, medium.

- [x] 8.1 Build the picker: agent (installed state, suggestion), repo list with browse, preselecting the group's repo, model and effort per agent, resume-or-fresh with last-used time, project actions, and keyboard-only use. Verify with Playwright cases for every scenario in `specs/new-tab-launcher`
- [x] 8.2 Add the low-quota warning with the suggested alternative and "start anyway". Verify with a Playwright case at 94% weekly use

## 9. Integration

Model: Opus, medium.

- [x] 9.1 Wire restore end to end (sweep, plan, starting one at a time, last-visible first) and the app-close path (flag, save, end). Verify with a headless test run of the built app (hidden window) using fake agent commands from settings: three tabs, one ended by the user, a forced kill, then a relaunch that restores exactly two and leaves no leftover processes
- [x] 9.2 Measure memory with no tabs and with ten fake tabs at full scrollback, and record the numbers in `docs/manual-checks.md` against the design targets
- [x] 9.3 Write `docs/manual-checks.md` for the real-window pass (real agents, drag and drop by hand, taskbar flash, reboot restore), then ask the user before running it

## Workflow follow-up

- [x] Archive the change once the user is happy with it (approved 2026-11-27; the real-window pass in `docs/manual-checks.md` is still to run)
