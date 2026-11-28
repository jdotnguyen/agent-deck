# Spec Delta

## ADDED Requirements

### Requirement: Foldered groups display their current git branch
When a group has an assigned folder that is a git repository or worktree, the group header in the rail SHALL display its current git branch (or short 7-character SHA on detached HEAD) as a subtle pill, read directly from `.git/HEAD` without spawning `git` subprocesses or polling timers.

#### Scenario: Group header shows branch pill
- **WHEN** group `js-fps` is assigned to a git repository on branch `feat/hud`
- **THEN** the `js-fps` group header displays the `feat/hud` branch pill
