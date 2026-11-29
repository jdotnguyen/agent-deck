# Spec Delta

## ADDED Requirements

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
