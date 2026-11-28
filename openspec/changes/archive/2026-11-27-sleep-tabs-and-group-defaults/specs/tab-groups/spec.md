# Spec Delta

## ADDED Requirements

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
