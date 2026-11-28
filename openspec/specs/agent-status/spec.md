# agent-status Specification

## Purpose
Works out, for every tab, whether its agent is busy, waiting for the user, finished its turn or has ended, so the user can see from the rail which sessions need them.

## Requirements

### Requirement: Each tab has a status
Every tab SHALL show one of these statuses: starting, running, waiting for you, finished, ended, or failed.

#### Scenario: Agent at work
- **WHEN** a tab's agent is producing output after the user sent a prompt
- **THEN** the tab shows running

### Requirement: Claude Code reports its own status
For Claude Code tabs, the app SHALL take the status from Claude Code's own events (prompt sent, waiting for permission or input, turn finished). It SHALL do this through settings passed only to sessions the app starts, and SHALL NOT change the user's own Claude Code settings files.

#### Scenario: Permission prompt
- **WHEN** Claude Code in a hidden tab stops to ask for permission
- **THEN** that tab and its group show waiting for you within a second

#### Scenario: User's settings untouched
- **WHEN** the app has started Claude Code sessions
- **THEN** `~/.claude/settings.json` and the repo's `.claude/settings*.json` files are unchanged

### Requirement: Other agents' status comes from their output
For agents without their own status events, the app SHALL treat a tab as running while it keeps producing output, and as finished once its output has been quiet for a few seconds after a burst of output.

#### Scenario: Codex goes quiet
- **WHEN** a Codex tab stops printing for 5 seconds after printing steadily
- **THEN** the tab shows finished

### Requirement: Status needing the user is noticeable
A tab that changes to waiting for you or finished while it is not visible SHALL stay marked until the user opens it. The app's taskbar button SHALL flash when this happens while the app window is not focused.

#### Scenario: Finished in the background
- **WHEN** a hidden tab's agent finishes while the user is in another program
- **THEN** the tab stays marked as finished until the user opens it, and the taskbar button flashes

### Requirement: Ended and failed are final
A tab whose program exited SHALL show ended (exit code 0) or failed (with its exit code), and no later output or event SHALL change that until the session is started again.

#### Scenario: Failed tab
- **WHEN** an agent exits with code 1
- **THEN** the tab shows failed with code 1 and a button to start it again

### Requirement: Optional alert chime when a tab newly needs attention
When alerts are unmuted and a tab newly transitions to `marked` in `waiting` or `failed` status, the app SHALL play a subtle notification chime. The rail header SHALL provide a mute toggle whose state persists across reloads.

#### Scenario: Muting and unmuting alerts
- **WHEN** the user clicks the mute toggle in the rail header
- **THEN** the toggle switches to muted (`aria-pressed="true"`), persists across reloads, and suppresses notification chimes until unmuted
