# Tasks

## 1. Shift+Enter: find the right sequences

- [x] 1.1 In a dev build (`npm run tauri dev`), temporarily make Shift+Enter send `\x1b\r` in a Claude Code tab and check whether a new line appears in the prompt without sending. Repeat with `\n`. Do the same for a Codex tab and an Antigravity tab. Record the working sequence per agent in design.md's mapping table, replacing the "from the test" entry. Verify that the table has a confirmed sequence for all three agents.

## 2. Shift+Enter: key handling

- [x] 2.1 In `src/lib/newline.ts` (its own module, so the test does not load xterm), export a `newlineFor(agent)` function that returns the confirmed sequence for Claude Code, Codex and Antigravity, and `null` for shell. Add `src/lib/newline.test.ts` covering each agent. Verify with `npm test`.
- [x] 2.2 Pass the tab's agent into `Terminals.start` (and the call sites in the deck), store it on the `View`, and extend the custom key handler: on a keydown of Shift+Enter without Ctrl, Alt or Meta, when `newlineFor` returns a sequence, send it through `handlers.input`, call `preventDefault()` and return false. Verify with `npm run check` and `npm test`.
- [x] 2.3 Check the `terminal-sessions` scenarios: a multi-line prompt in Claude Code and Codex, Enter alone still sends, and Shift+Enter in a shell tab behaves as before. Verified in two halves. The e2e test `Shift+Enter starts a new line in agent tabs, and Enter still sends` (`e2e/terminal.spec.ts`) checks that real key presses write `first\x1b\rsecond\r` for agent tabs and `\r` for a shell. The task 1.1 ConPTY probe checks that `\x1b\r` is a new line in each agent. A final hand check in `npm run tauri dev` is left for review.

## 3. Usage timer

- [x] 3.1 In `usage.rs` `refresh`, move the `running`/`stopped`/`recent` checks ahead of `installed(agent)`. Add a test with a counting `Source` that checks `installed` is not called on a tick when no fetch is due. Verify with `cargo test usage`.
- [x] 3.2 Cache each agent's resolved program path in `Clis`, reusing it while the file exists and dropping it when a fetch fails. Don't cache "not installed". Add tests for the cache being reused, the cache entry going after a failed fetch, and a newly installed program being found at the next due refresh. Verify with `cargo test usage`.

## 4. Status ticker

- [x] 4.1 In `status.rs`, add `Tracker::can_go_quiet()` (any Running tab with a steady run) and use it in `tick`'s filter so the two can't drift apart. Add a unit test showing it is false for only Claude or idle tabs, and true for a Codex tab that went Running. Verify with `cargo test status`.
- [x] 4.2 Make the ticker thread wait on a condvar (with a 5 s safety timeout) while `can_go_quiet()` is false, and notify it from `change()` whenever the tracker may have entered that state. Verify with the existing quiet-finish tests, plus a test that a Codex tab still goes Finished about 5 s after its output stops, when the ticker had been sleeping before the tab started.

## 5. Telemetry worker

- [x] 5.1 Add a telemetry worker (new module `telemetry_worker.rs`): one thread, a dirty set behind a mutex and condvar, `touch(tab)`, per-tab `(file, len, mtime)` memory, and a 3 s per-tab throttle that holds touches rather than dropping them. Emitting goes through a callback, so tests can capture it. Add unit tests for: repeated touches costing one read, an unchanged `(len, mtime)` skipping the read, and a touch inside the throttle window still read once the window passes. Verify with `cargo test telemetry`.
- [x] 5.2 Have the worker track Running tabs from status updates and touch them every 10 s, with no checks while no tab is Running. Add tests for the scenarios "Agent without tool reports still updates while running" and "Idle tabs are not checked". Verify with `cargo test telemetry`.
- [x] 5.3 In `main.rs`, replace the per-update `std::thread::spawn` read with `worker.touch(tab)` and a status feed, and call `touch` from the hook pipe callback for `PostToolUse` and `PostToolUseFailure`. Wrap each read so that a panic is logged and the worker keeps running (test `a_reader_that_panics_does_not_stop_the_worker`). `terminal_stop` also tells the worker to forget the tab. Verified with `npm run test:rust` and `npm run test:restore`, which launches the app with the worker managed. Watching the meter move during a real long Claude turn in `npm run tauri dev` is left for review.

## 6. Dropped files

- [x] 6.1 Add `src/lib/dropped.ts`. It has `dropText` (quote paths with whitespace, join with spaces) and `sendDroppedFiles` (hand the files to WebView2 with the string `{"agentDeckDrop":tab}`). Add unit tests in `dropped.test.ts`. Verify with `npm test`.
- [x] 6.2 Add `src-tauri/src/dropped.rs`: a `WebMessageReceived` handler that reads the drop message's `ICoreWebView2File` paths and emits `files-dropped`. Attach it in `main.rs` setup. Add unit tests for recognising the message. Verify with `cargo test dropped`.
- [x] 6.3 In `App.svelte`, take file drops over the terminal stage and refuse them elsewhere. In the deck, paste the paths of `files-dropped` into the tab (`Terminals.paste`). Add the e2e test `files dropped on the terminal have their paths typed in`, covering a drop on the terminal, a drop on the rail and quoting. Verified with Playwright. Dropping a real file from Explorer in `npm run tauri dev` is left for review.

## 7. Integration

- [x] 7.1 Run `npm run build`, `npm test`, `npm run test:rust` and `npx playwright test`, and verify that all pass.
- [x] 7.2 Leave the dev build idle with a few agent tabs open for a minute. Verify in Process Monitor (or Task Manager's CPU column) that there is no periodic PATH search and no 250 ms wake-ups while no Codex or Antigravity turn is running.

## Workflow follow-up

- Archive `antigravity-windows-and-transcript-lookup` first: this change's `session-hud` delta builds on that change's version of the requirement.
- Archive this change after review, which updates `openspec/specs/session-hud` and `openspec/specs/terminal-sessions`.
