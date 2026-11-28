# tab-groups Specification

## Purpose
Lays out every open session as a tab in a vertical rail on the left, sorted into groups the user can edit, so many agents across many repos stay easy to find.

## Requirements

### Requirement: Tabs sit in a vertical rail
The app SHALL show all tabs in a vertical rail on the left. Each tab shows its agent (by colour and icon), its title, its repo, and its status.

#### Scenario: Several tabs open
- **WHEN** a Claude Code tab and a Codex tab are open in `js-fps`
- **THEN** both appear in the rail, each with its agent's colour, its title, `js-fps`, and a status mark

### Requirement: Tabs belong to groups
Every tab SHALL belong to exactly one group. When a target group is specified for a new tab, the tab SHALL join that group; otherwise it SHALL join the group for its repo, which is created if it does not exist yet.

#### Scenario: First tab in a repo
- **WHEN** the user opens a new tab in `agent-deck` with no explicit target group and no group for `agent-deck` exists
- **THEN** a group named `agent-deck` is created and the tab is placed in it

#### Scenario: New tab opened for a chosen group
- **WHEN** the user opens a new tab in `agent-deck` while targeting group `Scratch`
- **THEN** the tab is placed at the end of group `Scratch`, group `Scratch` is expanded, and no new group is created for `agent-deck`

### Requirement: Groups can be edited
The user SHALL be able to create an empty group, rename a group, assign, change, or clear its folder, give it a colour, collapse or expand it, and delete it. Deleting a group that still holds tabs SHALL ask first and close those tabs.

#### Scenario: Rename and colour
- **WHEN** the user renames group `js-fps` to `Thalassa` and picks teal
- **THEN** the group header shows `Thalassa` in teal, and new `js-fps` tabs still join it

#### Scenario: Assign a folder to an empty group
- **WHEN** the user creates an empty group `Backend`, chooses "Set folder..." from its menu, and picks `C:\repos\api`
- **THEN** `Backend` is saved with folder `C:\repos\api`, its folder persists across restarts, and opening a new tab from `Backend` preselects `C:\repos\api`

#### Scenario: Change or clear a group's folder
- **WHEN** the user chooses "Change folder..." or "Clear folder" from a group's menu
- **THEN** the group's assigned folder is updated or cleared accordingly and saved, without closing existing tabs in the group

#### Scenario: Delete a group with tabs
- **WHEN** the user deletes a group holding two running tabs and confirms
- **THEN** both tabs are closed as if the user had closed each one, and the group is removed

### Requirement: Groups expose a quick new-tab button
Every group header in the rail SHALL include a `+` button that opens the new-tab picker targeting that group, whether or not the group has an assigned folder.

#### Scenario: Add tab from a group with a folder
- **WHEN** the user clicks the `+` button on group `js-fps` (which has folder `C:\repos\js-fps`)
- **THEN** the new-tab picker opens with group `js-fps` selected and folder `C:\repos\js-fps` preselected

#### Scenario: Add tab from a group without a folder
- **WHEN** the user clicks the `+` button on an empty group `Scratch` that has no assigned folder
- **THEN** the new-tab picker opens with group `Scratch` selected and allows choosing or browsing to any folder

### Requirement: Tabs and groups can be reordered
The user SHALL be able to drag a tab within its group, drag it into another group, and drag groups to reorder them.

#### Scenario: Move a tab to another group
- **WHEN** the user drags a tab from `js-fps` into `Thalassa review`
- **THEN** the tab appears in `Thalassa review` where it was dropped, and its program keeps running

### Requirement: Collapsed groups summarise status
A collapsed group SHALL show how many tabs it holds and the most urgent status among them, in this order: waiting for you, then failed, then finished, then running.

#### Scenario: Waiting tab inside a collapsed group
- **WHEN** one tab in a collapsed group is waiting for the user
- **THEN** the group header shows the waiting mark

### Requirement: Tabs can be renamed
A tab's title SHALL default to the agent name. The user SHALL be able to rename it, and the new name is kept across restarts.

#### Scenario: Rename a tab
- **WHEN** the user renames a tab to `VO casting`
- **THEN** the rail shows `VO casting`, and it still does after the app restarts

### Requirement: Keyboard switching
The user SHALL be able to move to the next or previous tab, open a new tab and close the current tab from the keyboard. These shortcuts SHALL be ones the agent CLIs do not use themselves.

#### Scenario: Next tab
- **WHEN** the user presses the next-tab shortcut
- **THEN** the next tab in rail order becomes visible and takes keyboard focus

### Requirement: Tabs and groups can be put to sleep and woken on demand
The user SHALL be able to put an awake tab or all awake tabs in a group to sleep from its menu. Sleeping a tab SHALL stop its underlying program while keeping the tab and its saved session in the rail with a sleeping indicator. Clicking a sleeping tab or choosing Wake SHALL resume its session on demand.

#### Scenario: Sleep and wake a single tab
- **WHEN** the user chooses `Sleep` from a running tab's context menu
- **THEN** the tab's program is stopped, the tab stays in the rail with a `sleeping` status mark, and clicking the tab wakes it and resumes its session

#### Scenario: Sleep a group
- **WHEN** the user chooses `Sleep group` from a group's menu while it holds two running tabs
- **THEN** both tabs' programs are stopped and both tabs show the `sleeping` status mark

#### Scenario: Closing a sleeping tab does not prompt
- **WHEN** the user closes a sleeping tab
- **THEN** the tab is removed immediately without asking for confirmation

### Requirement: Foldered groups display their current git branch
When a group has an assigned folder that is a git repository or worktree, the group header in the rail SHALL display its current git branch (or short 7-character SHA on detached HEAD) as a subtle pill, read directly from `.git/HEAD` without spawning `git` subprocesses or polling timers.

#### Scenario: Group header shows branch pill
- **WHEN** group `js-fps` is assigned to a git repository on branch `feat/hud`
- **THEN** the `js-fps` group header displays the `feat/hud` branch pill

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
