# Spec Delta

## ADDED Requirements

### Requirement: Pick the target group
The picker SHALL allow choosing which group the new tab joins. When opened from a group's `+` button or group menu, the picker SHALL default to that group while allowing the user to select any other existing group or automatic repo-based grouping. When opened from the top new-tab button or shortcut, the picker SHALL default to automatic repo-based grouping while allowing the user to select any existing group.

#### Scenario: Opened from a group defaults to that group
- **WHEN** the user clicks `+` on group `Thalassa` and starts a new tab without changing the Group field
- **THEN** the new tab is created inside group `Thalassa`

#### Scenario: User overrides the default group in the picker
- **WHEN** the user clicks `+` on group `Thalassa`, changes the Group field to `Scratch`, and starts a new tab
- **THEN** the new tab is created inside group `Scratch`

#### Scenario: Opened from top new-tab button defaults to automatic grouping
- **WHEN** the user clicks the top `+ New tab` button (or presses `Ctrl+Shift+T`) and starts a tab in `agent-deck` without changing the Group field
- **THEN** the Group field defaults to automatic repo-based grouping and the tab joins the `agent-deck` group (creating it if needed)

## MODIFIED Requirements

### Requirement: Pick the repo
The picker SHALL list every git repo directly under the configured root folder, plus the root folder itself, and allow browsing to any other folder. When the picker opens from a group that has an assigned folder, it SHALL preselect that folder. When the picker opens from a group without an assigned folder, it SHALL still open normally and allow choosing or browsing to any folder.

#### Scenario: Default root
- **WHEN** the root folder is `C:\Users\justi\Documents\Git\graphql-react`
- **THEN** its repos, such as `js-fps`, are listed, and so is the root folder itself

#### Scenario: Opened from a group with an assigned folder
- **WHEN** the picker opens from a group assigned to `C:\repos\custom-app`
- **THEN** `C:\repos\custom-app` is preselected in the folder list even if it is outside the configured root folder

#### Scenario: Opened from a group without an assigned folder
- **WHEN** the picker opens from an empty group with no assigned folder
- **THEN** the picker opens with that group selected and lets the user pick any listed repo or browse for a folder
