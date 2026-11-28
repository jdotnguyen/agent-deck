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
Every tab SHALL belong to exactly one group. A new tab joins the group for its repo, which is created if it does not exist yet.

#### Scenario: First tab in a repo
- **WHEN** the user opens a new tab in `agent-deck` and no group for it exists
- **THEN** a group named `agent-deck` is created and the tab is placed in it

### Requirement: Groups can be edited
The user SHALL be able to create an empty group, rename a group, give it a colour, collapse or expand it, and delete it. Deleting a group that still holds tabs SHALL ask first and close those tabs.

#### Scenario: Rename and colour
- **WHEN** the user renames group `js-fps` to `Thalassa` and picks teal
- **THEN** the group header shows `Thalassa` in teal, and new `js-fps` tabs still join it

#### Scenario: Delete a group with tabs
- **WHEN** the user deletes a group holding two running tabs and confirms
- **THEN** both tabs are closed as if the user had closed each one, and the group is removed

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
