# Proposal

## Why

When running agents across multiple repositories or git worktrees, it is easy to lose track of which branch each project group is currently checked out on, and a silent taskbar flash is easy to miss when a background agent pauses for input or fails. Reading `.git/HEAD` directly in Rust (zero `git.exe` spawns) and playing a subtle, mutable Web Audio chime on `waiting`/`failed` transitions gives instant ambient awareness with essentially zero CPU or RAM cost.

## What Changes

- **Git branch pill on group headers**:
  - Add pure-Rust `repos::git_branch` (reading `.git/HEAD` directly for both standard repos and worktrees/submodules, handling detached HEADs as 7-char SHAs, never spawning `git.exe`) and a `git_branches` Tauri command.
  - Refresh group branches strictly on events (boot, group folder change, turn completion, and window focus—never on a timer) and display a subtle branch pill on each foldered group header in `Rail.svelte`.
- **Unfocused alert chime with mute toggle**:
  - Add a tiny Web Audio API chime helper (`src/lib/alerts.ts`) that plays a gentle tone when a tab newly becomes `marked` in `waiting` or `failed` state while unmuted.
  - Add a mute/unmute toggle button in the rail header persisted in `localStorage`.

## Capabilities

### New Capabilities

<!-- None: extends existing tab-groups and agent-status capabilities. -->

### Modified Capabilities

- `tab-groups`: Foldered group headers display their current git branch pill, refreshed on events without spawning `git.exe`.
- `agent-status`: Plays a subtle, mutable alert chime when a tab newly needs attention (`waiting` or `failed` while marked).

## Impact

- **Rust backend (`src-tauri/src/repos.rs`, `src-tauri/src/main.rs`)**: Add `git_branch`, `git_branches` command, and Rust unit tests covering normal repos, worktrees, detached HEADs, and non-git folders.
- **Frontend (`src/lib/backend.ts`, `src/lib/alerts.ts`, `src/lib/deck.svelte.ts`, `src/lib/components/Rail.svelte`, `src/App.svelte`)**: Branch map + event-driven refresh, Web Audio chime + mute toggle, branch pill and mute button in `Rail.svelte`.
- **E2E tests (`e2e/harness.ts`, `e2e/rail.spec.ts`)**: Mock `git_branches` in harness and cover branch pill rendering and mute toggle behavior.
