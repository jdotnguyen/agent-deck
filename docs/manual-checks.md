# Manual checks

Checks that need the real app window. Run them only when the user agrees.

## Single instance

The tests check that a second copy exits without touching anything, but not that the window comes forward.

- With the app open behind another program, start it again. Its window comes to the front and no second window or taskbar button appears.
- The same with the app minimised.

## Processes

- With a few agent tabs running, end `agent-deck.exe` from Task Manager. Afterwards none of those tabs' agents, console hosts or tools is still running.
- Known limit: a program an agent opens joins the app's job too, so it closes with the app. With no browser running, have an agent open a URL, close the app, and note whether the browser closed with it.

## Real agents

Run these from a fresh install (`npm run tauri build`, then the installer), in a repo the CLIs already trust, such as `js-fps`. Each turn uses a little quota.

- Open a Claude Code, a Codex and an Antigravity tab from the picker. Each starts in the repo with the chosen model and effort, and shows its own prompt with no trust or login question left unanswered.
- In each, send a short prompt that needs no tools. The tab shows running, then finished, and the usage strip still reads.
- Give Claude Code a prompt that needs a permission. The tab shows waiting within about a second; after the answer it shows running, then finished.
- Switch to another tab while an agent works. When it finishes, its tab is marked; opening it clears the mark.
- Type `/exit` in the Claude Code tab. Its tab shows ended with "start again", which resumes the same conversation.

## Taskbar flash

- With an agent working, switch to another program. When the agent finishes or waits, the app's taskbar button flashes, and stops when the app is brought back.
- With the app in front, the same turn ends with no flash.

## Restore and closing

The hidden test (`npm run test:restore`) covers this with stand-in agents. These check it with real ones and a real window.

- With the three real tabs above, plus one that ended by `/exit`, close the window. Open the app again. The three come back in the same groups and order, the last visible one shown and started first, each in its own conversation (its earlier prompt is there). The ended one is gone.
- Ask each restored agent what the last prompt was, to be sure the conversation was resumed rather than just the folder.
- End `agent-deck.exe` from Task Manager with the tabs running. Open it again: the same tabs come back, and Task Manager shows no agent, `conhost.exe` or `msedgewebview2.exe` left from the killed copy.
- Restart Windows with the tabs open, log in and open the app. The tabs come back as after a close.
- A Claude Code tab opened and closed without a prompt comes back as a new conversation in the same folder, with the same model and effort.
- Known limit: an agent stopped in the middle of a tool when the app closes may leave a half-written file, as closing a terminal window does.

## Rail and terminals

The page's tests run in headless Edge with a stand-in backend and a software WebGL.

- Drag a tab within its group and into another, and a group above another, by hand.
- Drop a file from Explorer onto a terminal: its path is typed in, in quotes if it has a space, and nothing is sent. Drop several files: their paths are typed in, one space apart. Drop a screenshot into a Claude Code tab: Claude Code picks it up as an image. Drop a file onto the rail: nothing happens, and the app stays.
- Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+Shift+T and Ctrl+Shift+W reach the app, with the focus in a terminal and in the rail.
- In a tab, Ctrl+V and Ctrl+Shift+V paste, and Ctrl+C copies a selection and interrupts without one.
- Text is drawn crisply on the real GPU, also after switching tabs many times and at the display's scaling.
- Minimise and restore the window. The visible tab's program is not redrawn at a tiny size.
- Press F5 and Ctrl+R with the focus outside the terminal, and note whether the page reloads (which would lose the terminals' contents).

## New-tab picker

- The repos, models and project actions shown match the launcher's for the same folders.
- "Browse…" opens the folder dialog over the window, starting at the chosen repo. Choosing a folder selects it, and cancelling changes nothing.
- For each agent with an earlier conversation in a repo, "Resume last conversation" shows a believable time and opens that conversation.
- Pick a project action ("Dev server"). It runs in a shell tab in the repo.
- With the keyboard alone: Ctrl+Shift+T, the arrows and Tab through every field, an open drop-down list, Enter and Escape.

## Measurements

Numbers from the tests, for comparing against the design targets. These need no window.

### 10 MB output burst (task 4.2)

`cargo test --bin agent-deck burst -- --nocapture` (`pty::tests::a_10_mb_burst_arrives_whole`): `cmd /c type` of a 10.2 MB file of 100,000 numbered lines, in a 200 x 50 console, through the reader, the batching and a Tauri channel. The output goes to a file as it arrives, so the test's own memory stays out of the numbers.

Measured 2026-11-27, debug build, three runs:

| | |
|---|---|
| Time | 4.8 s (about 2.0 MB/s) |
| Delivered | 10.2 MB, every line, in order |
| Sends | about 580, the largest 21 KB (cap 64 KB) |
| Test process working set | +1.0 MB at peak |
| Console host (`conhost.exe`) | 8.4 MB peak working set |

- ConPTY's rendering sets the pace, not the batching. The console host draws the text and hands it on a frame at a time, which is why no send comes near the 64 KB cap.
- ConPTY does not pass the bytes on unchanged. For example, it writes some spaces as cursor moves (`ESC[1C`). "All delivered" therefore means that every line arrives in order.
- The app's own buffering per tab is bounded at about 200 KB: 8 queued reads of 16 KB plus one batch.

### Memory with no tabs and with ten full tabs (task 9.2)

`cargo test --manifest-path src-tauri/Cargo.toml --features custom-protocol --test restore -- --ignored --nocapture`, after `vite build` (`memory_with_no_tabs_and_ten_full_tabs`): the debug app, hidden, with the page built in. First no tabs, measured 10 s after loading. Then ten shell tabs that each print 6,000 lines (past the 5,000-line default scrollback) and end, measured 10 s after the last one ended. The numbers add up the app and every process under it, which are mostly WebView2's.

Measured 2026-11-27, three runs:

| | No tabs | Ten full tabs | Design target |
|---|---|---|---|
| Processes | 8 | 8 | |
| Private bytes | 169-170 MB | 378-390 MB | under about 250 MB with no tabs |
| Per tab (private, ten tabs less none, over ten) | | 20.8-22.1 MB | under about 30 MB per tab |
| Working set, summed | 346 MB | 517-522 MB | |

- Both targets are met on private bytes, the memory each process holds for itself.
- The summed working set is over 250 MB with no tabs. It counts the shared WebView2 DLLs once per process, so it overstates what the app costs.
- The tabs had ended, so the numbers are the page's terminals and buffers, not the programs. A running agent adds its own processes, which the app does not control.
- The window was hidden, so the page may not have drawn as a shown window does. During the pass above, check Task Manager with ten tabs at full scrollback, then after switching through them.
