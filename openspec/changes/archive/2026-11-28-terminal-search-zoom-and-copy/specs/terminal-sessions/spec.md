# Spec Delta

## ADDED Requirements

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
