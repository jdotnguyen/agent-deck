# Spec Delta

## ADDED Requirements

### Requirement: Send quick-command snippets from the session HUD
The session HUD SHALL render configurable quick-command snippet buttons (defaulting to `/compact`) beside the clear button for running agent tabs. Clicking a snippet button SHALL write its command followed by a carriage return to the active tab's terminal and return focus to the terminal.

#### Scenario: Clicking a snippet sends the command to the terminal
- **WHEN** the user clicks the `/compact` snippet button on a running Claude Code tab
- **THEN** `/compact\r` is written to that tab's terminal and keyboard focus returns to the terminal
