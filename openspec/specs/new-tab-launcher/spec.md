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

### Requirement: Pick the repo
The picker SHALL list every git repo directly under the configured root folder, plus the root folder itself, and allow browsing to any other folder. When the picker opens from inside a group, it SHALL preselect that group's repo.

#### Scenario: Default root
- **WHEN** the root folder is `C:\Users\justi\Documents\Git\graphql-react`
- **THEN** its repos, such as `js-fps`, are listed, and so is the root folder itself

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
