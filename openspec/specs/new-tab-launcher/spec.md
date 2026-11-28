# new-tab-launcher Specification

## Purpose
When the user opens a new tab, lets them pick which agent to run, in which repo, with which model, effort and session, and warns them before they start an agent that is close to its usage limit.

## Requirements

### Requirement: The picker opens only for new tabs
The app SHALL show the picker when the user asks for a new tab, and at no other time.

#### Scenario: New tab
- **WHEN** the user clicks the new-tab button or presses its shortcut
- **THEN** the picker opens

#### Scenario: App launch
- **WHEN** the app starts with saved tabs
- **THEN** no picker is shown

#### Scenario: App launch with nothing saved
- **WHEN** the app starts with no saved tabs
- **THEN** the empty rail shows a new-tab button, and the picker opens only when it is used

### Requirement: Pick the agent
The picker SHALL list Claude Code, Codex and Antigravity. An agent whose CLI is not installed is shown but cannot be picked. The agent with the most room left on its limits SHALL be marked as the suggestion.

#### Scenario: CLI missing
- **WHEN** `agy` is not on the PATH
- **THEN** Antigravity is greyed out with a note that it is not installed

### Requirement: Pick the project
The picker SHALL list recently opened project folders (most recent first, persisted across restarts) and allow browsing to any folder. Opening a tab or assigning a folder to a group SHALL move that folder to the top of the recent list. When the picker opens from a group with an assigned folder, it SHALL preselect that folder; when opened from a group without one, it SHALL still open normally and allow choosing a recent project or browsing.

#### Scenario: Lists recent projects in recency order
- **WHEN** the user opens the top `+ New tab` picker after having opened tabs in `C:\repos\js-fps` and then `C:\work\api`
- **THEN** the project dropdown lists `api` first and `js-fps` second (not a root-folder directory scan), and persists that order across restarts

#### Scenario: No recent projects yet
- **WHEN** the user opens the picker with no saved recent projects and no preselected folder
- **THEN** the dropdown indicates no recent projects are available, `Start` stays disabled until a folder is chosen via `Browse…`, and choosing a folder enables `Start`

#### Scenario: Disambiguating duplicate folder names
- **WHEN** two recent projects share the same folder name (such as `C:\work\app` and `C:\personal\app`)
- **THEN** the dropdown distinguishes them by showing their full paths

#### Scenario: Opened from a group with an assigned folder
- **WHEN** the picker opens from a group assigned to `C:\repos\custom-app`
- **THEN** `C:\repos\custom-app` is preselected in the folder list even if it is not yet in the recent list

#### Scenario: Opened from a group without an assigned folder
- **WHEN** the picker opens from an empty group with no assigned folder
- **THEN** the picker opens with that group selected and lets the user pick any recent project or browse for a folder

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

### Requirement: Pick model, effort and session
The picker SHALL offer the chosen agent's models and effort levels, with "the CLI's default" as the first choice. When the chosen repo has an earlier conversation with that agent, it SHALL offer to resume it, and otherwise start fresh.

#### Scenario: Codex efforts follow the model
- **WHEN** the user picks a Codex model
- **THEN** only the effort levels that model supports are offered

#### Scenario: Earlier conversation exists
- **WHEN** the user picks Claude Code and `js-fps`, where Claude Code has an earlier conversation
- **THEN** "Resume last conversation" is offered, with when it was last used

### Requirement: Warn before starting a nearly used-up agent
When a usage limit the chosen agent and model would draw on is at or above the low-quota threshold (90% by default), the picker SHALL say so before starting the agent and suggest an installed agent that is not low. It SHALL still let the user go ahead.

#### Scenario: Claude weekly limit at 94%
- **WHEN** the user picks Claude Code and its weekly limit is at 94%
- **THEN** the picker shows the limit and its reset time, suggests Codex if Codex has room, and offers "start anyway"

### Requirement: Project actions
The picker SHALL also offer the chosen repo's project actions from the actions file. Picking one opens a shell tab that runs that command in the repo.

#### Scenario: Dev server action
- **WHEN** the user picks the `js-fps` action "Dev server"
- **THEN** a shell tab opens in `js-fps` running `npm run dev`

### Requirement: Keyboard-driven picker
Every choice in the picker SHALL be reachable with the keyboard alone, and Enter SHALL start the tab with the current choices.

#### Scenario: Quick start
- **WHEN** the user opens the picker and presses Enter straight away
- **THEN** a tab starts with the suggested agent in the preselected repo, using the CLI's own defaults

### Requirement: Groups remember their preferred agent, model, and effort
Opening an agent tab in a group SHALL record that agent, model, and effort as the group's defaults. When the new-tab picker opens for that group (or the user switches the Group field to it), the picker SHALL preselect the group's default agent (if installed), model, and effort.

#### Scenario: Picker preselects the group's remembered defaults
- **WHEN** the user opens a Claude Code tab with model `sonnet` and effort `high` in group `js-fps`, and later clicks `+` on `js-fps`
- **THEN** the picker opens with Claude Code, model `sonnet`, and effort `high` preselected even when another agent has more quota room
