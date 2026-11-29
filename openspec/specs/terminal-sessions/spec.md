# terminal-sessions Specification

## Purpose
Runs one agent CLI or shell command per tab inside an embedded terminal that behaves like a normal console for that program, and reports when the program ends.

## Requirements

### Requirement: Each tab runs one program in a real console
The app SHALL run each tab's program in a pseudo-console in the tab's folder, so terminal programs (the agents' full-screen interfaces, colours, cursor keys, mouse, paste) behave as they do in Windows Terminal.

#### Scenario: Agent interface works in a tab
- **WHEN** a Claude Code tab starts in `C:\Users\justi\Documents\Git\graphql-react\js-fps`
- **THEN** Claude Code's interface draws in the tab with its colours, and typing, arrow keys, Ctrl+C and paste reach it

#### Scenario: Program starts in the tab's folder
- **WHEN** a tab starts with a folder set
- **THEN** the program's working directory is that folder

### Requirement: Terminal follows the tab's size
The app SHALL resize the pseudo-console whenever the visible terminal area changes size, so the program redraws at the new size.

#### Scenario: Window resized
- **WHEN** the user resizes the app window or collapses the tab rail
- **THEN** the program in the visible tab is told the new column and row count and redraws to fit

### Requirement: Hidden tabs keep running
A tab that is not visible SHALL keep its program running and keep collecting its output, so switching back shows everything printed while it was hidden.

#### Scenario: Output while hidden
- **WHEN** an agent prints output while the user is looking at another tab
- **THEN** switching back to that tab shows that output in place

### Requirement: Scrollback is bounded
Each tab SHALL keep a limited scrollback (5,000 lines by default, adjustable in settings), so long sessions cannot grow memory without limit.

#### Scenario: Long session
- **WHEN** a tab has printed more lines than the scrollback limit
- **THEN** the oldest lines are dropped and memory for that tab stays bounded

### Requirement: The app reports how a program ended
When a tab's program exits, the app SHALL record whether the user ended it or it was ended by the app, and the program's exit code.

#### Scenario: User types exit
- **WHEN** the agent CLI exits on its own with exit code 0, because the user typed `/exit`, `exit` or similar
- **THEN** the tab shows that the session ended, and the session counts as ended by the user

#### Scenario: Program fails
- **WHEN** the program exits on its own with a non-zero exit code
- **THEN** the tab shows the exit code and offers to start the session again, and the session does not count as ended by the user

#### Scenario: App stops the program
- **WHEN** the app stops a program because the app is closing
- **THEN** the session does not count as ended by the user

### Requirement: Closing a tab ends its program
Closing a tab SHALL end its program and every process the program started. The app SHALL ask first while the program is still running.

#### Scenario: Close a running tab
- **WHEN** the user closes a tab whose agent is still running and confirms
- **THEN** the agent and its child processes are ended and the tab is removed

### Requirement: Programs never outlive the app
Every process a tab starts SHALL end when the app process ends, including when the app crashes or is killed.

#### Scenario: App is killed
- **WHEN** the app process is ended from Task Manager while three agent tabs are running
- **THEN** none of those agent processes, or the processes they started, are still running afterwards

### Requirement: Search terminal scrollback with Ctrl+F
Pressing `Ctrl+F` while a non-sleeping tab is active SHALL open a compact search bar over the terminal pane. Typing or pressing Enter SHALL highlight matching text in the active terminal's buffer, with Previous/Next and case-sensitivity controls, and pressing Escape SHALL close the bar, clear highlights, and return focus to the terminal.

#### Scenario: Find text in terminal output
- **WHEN** a tab has printed `error: missing token` and the user presses `Ctrl+F`, types `missing token`, and presses `Enter`
- **THEN** the search bar is visible, matches the text in the terminal buffer, and closes cleanly on `Escape`

### Requirement: Adjust terminal font size live with zoom shortcuts
Pressing `Ctrl+=` (zoom in), `Ctrl+-` (zoom out), or `Ctrl+0` (reset to `14px`) SHALL update the terminal font size within `9..=28px`, refit the active terminal immediately, and persist `fontSize` to `settings.json`.

#### Scenario: Zoom in and reset terminal font size
- **WHEN** the user presses `Ctrl+=` and then `Ctrl+0`
- **THEN** `settings_save` persists `fontSize: 15` and then `fontSize: 14`, refitting the terminal each time

### Requirement: Copy a tab's terminal buffer to the clipboard
The user SHALL be able to copy a tab's terminal buffer to the clipboard from its context menu (`Copy output`) or the `Ctrl+K` command palette (`Copy terminal output`).

#### Scenario: Copy output from tab menu
- **WHEN** the user right-clicks a tab that has printed `build succeeded` and selects `Copy output`
- **THEN** the clipboard contains `build succeeded`

### Requirement: Shift+Enter inserts a new line in agent tabs
In a Claude Code, Codex or Antigravity tab, pressing Shift+Enter SHALL insert a new line in the agent's prompt instead of sending it. It sends the input the agent reads as a new line, not a carriage return. Enter alone SHALL still send. Shell tabs SHALL receive Shift+Enter unchanged.

#### Scenario: Multi-line prompt in Claude Code
- **WHEN** the user types `first`, presses Shift+Enter, types `second`, and presses Enter in a Claude Code tab
- **THEN** Claude Code receives one message with `first` and `second` on separate lines

#### Scenario: Multi-line prompt in Codex
- **WHEN** the user presses Shift+Enter in a Codex tab's prompt
- **THEN** a new line is started in the prompt and nothing is sent

#### Scenario: Enter alone still sends
- **WHEN** the user presses Enter without Shift in an agent tab
- **THEN** the prompt is sent as before

#### Scenario: Shell tab is unchanged
- **WHEN** the user presses Shift+Enter in a shell tab
- **THEN** the shell receives the same input as before this change

### Requirement: Files dropped on a terminal type their paths
Dropping files from Explorer onto the visible tab's terminal SHALL type their full paths into that tab as a paste, as Windows Terminal does. A path with a space SHALL be put in double quotes, and several paths SHALL be one space apart. Nothing is sent: the user still presses Enter. Files dropped anywhere else in the window SHALL be refused, and SHALL never open in place of the app. Dragging tabs and groups in the rail SHALL work as before.

#### Scenario: Screenshot dropped into Claude Code
- **WHEN** the user drops `C:\My Files\shot.png` onto a Claude Code tab's terminal
- **THEN** `"C:\My Files\shot.png"` is typed into its prompt, and nothing is sent

#### Scenario: Several files
- **WHEN** the user drops `C:\work\a.md` and `C:\work\b.md` onto a terminal together
- **THEN** `C:\work\a.md C:\work\b.md` is typed into that tab

#### Scenario: Dropped on the rail
- **WHEN** the user drops a file onto the tab rail
- **THEN** nothing is typed and the app stays as it was
