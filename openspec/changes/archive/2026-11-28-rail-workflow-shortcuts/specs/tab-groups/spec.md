# Spec Delta

## ADDED Requirements

### Requirement: Jump to the next tab needing attention
When one or more tabs are `waiting`, `failed`, or marked `finished`, the rail SHALL display a compact attention badge showing the count, and clicking it or pressing `Ctrl+Shift+U` SHALL activate the next urgent tab (prioritizing `waiting`, then `failed`, then marked `finished`).

#### Scenario: Jump to a waiting tab with Ctrl+Shift+U
- **WHEN** tab `one` is active and hidden tab `three` enters `waiting`
- **THEN** the rail displays the attention badge and pressing `Ctrl+Shift+U` activates tab `three`

### Requirement: Pin tabs to keep them at the top and exempt from Sleep inactive
The user SHALL be able to pin or unpin a tab from its context menu. Pinned tabs SHALL persist across restarts, move to the top of their group with a pin indicator, and be skipped by `Sleep inactive tabs`.

#### Scenario: Pinned tab stays awake during Sleep inactive tabs
- **WHEN** tab `two` is pinned, tab `one` is active, and the user runs `Sleep inactive tabs`
- **THEN** unpinned tab `three` is put to sleep while pinned tab `two` remains awake

### Requirement: Duplicate a tab in the same group and folder
The user SHALL be able to duplicate a tab via its context menu (`Duplicate`) or `Ctrl+Shift+D`, opening a fresh tab with the same agent, folder, group, model, effort, and command.

#### Scenario: Duplicate active tab with Ctrl+Shift+D
- **WHEN** the user presses `Ctrl+Shift+D` while tab `three` (`agent-deck`, Claude Code) is active
- **THEN** a new Claude Code tab starts in `agent-deck` inside the same group

### Requirement: Open or copy a foldered group's path
Foldered group menus SHALL include `Open in Explorer` and `Copy folder path` actions.

#### Scenario: Open in Explorer and copy folder path
- **WHEN** the user chooses `Open in Explorer` or `Copy folder path` from group `js-fps`'s menu
- **THEN** `open_folder` is called with `js-fps`'s folder or the folder path is copied to the clipboard
