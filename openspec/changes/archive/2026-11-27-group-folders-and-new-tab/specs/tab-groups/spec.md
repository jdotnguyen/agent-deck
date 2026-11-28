# Spec Delta

## ADDED Requirements

### Requirement: Groups expose a quick new-tab button
Every group header in the rail SHALL include a `+` button that opens the new-tab picker targeting that group, whether or not the group has an assigned folder.

#### Scenario: Add tab from a group with a folder
- **WHEN** the user clicks the `+` button on group `js-fps` (which has folder `C:\repos\js-fps`)
- **THEN** the new-tab picker opens with group `js-fps` selected and folder `C:\repos\js-fps` preselected

#### Scenario: Add tab from a group without a folder
- **WHEN** the user clicks the `+` button on an empty group `Scratch` that has no assigned folder
- **THEN** the new-tab picker opens with group `Scratch` selected and allows choosing or browsing to any folder

## MODIFIED Requirements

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
