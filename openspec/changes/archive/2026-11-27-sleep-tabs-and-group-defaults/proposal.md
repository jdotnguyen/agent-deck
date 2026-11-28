# Proposal

## Why

Keeping many agent tabs open across projects lets each live CLI process (`claude`, `codex`, `agy`) consume 100–300 MB of RAM even when idle, and opening a new tab inside a project group always falls back to the global quota suggestion instead of remembering which agent, model, and effort you prefer for that group. Adding tab/group hibernation (Sleep/Wake) and per-group default agent/model/effort memory cuts idle RAM dramatically while making multi-project workflows faster.

## What Changes

- **Hibernate / Sleep tabs and groups**:
  - Persist `sleeping: bool` (default `false`) on `Tab` in `state.json` / `Rail`.
  - Add `Sleep` / `Wake` to each tab's context menu and `Sleep group` to each group's context menu (plus a `Deck.sleepInactive()` helper for sleeping all non-active tabs).
  - Putting a tab to sleep stops its CLI process (`terminal_stop`), releases its xterm instance/scrollback, keeps its saved `session_id` and rail position, and renders a dimmed row with a `sleeping` (`z`) status mark.
  - Clicking a sleeping tab (or choosing `Wake`) wakes it and resumes its saved `session_id` on demand.
  - On app launch, `restore_plan` keeps sleeping tabs in the rail without starting their processes.
- **Per-group default agent, model, and effort**:
  - Persist optional `defaultAgent`, `defaultModel`, and `defaultEffort` on `Group` in `state.json` / `Rail`.
  - Opening an agent tab in a group automatically records that group's preferred agent, model, and effort.
  - Opening the new-tab picker from a group (or switching the picker's `Group` dropdown to one with saved defaults) preselects that group's preferred agent (if installed), model, and effort while keeping quota warnings intact.

## Capabilities

### New Capabilities

<!-- None: extends existing tab-groups, session-restore, and new-tab-launcher capabilities. -->

### Modified Capabilities

- `tab-groups`: Tabs and groups can be put to sleep to stop their CLI processes while keeping them in the rail, and woken on click; groups remember their default agent, model, and effort.
- `session-restore`: Sleeping tabs are kept in the rail across restarts without spawning their CLI processes until the user wakes them.
- `new-tab-launcher`: Opening the picker for a group with saved defaults preselects that group's preferred agent, model, and effort.

## Impact

- **Rust backend (`src-tauri/src/state.rs`)**: Add `sleeping: bool` to `Tab`, `default_agent`/`default_model`/`default_effort` to `Group` (all `#[serde(default)]`), skip sleeping tabs in `restore_plan`'s `starts`, and add Rust unit tests.
- **Frontend state & model (`src/lib/types.ts`, `src/lib/rail.ts`, `src/lib/rail.test.ts`, `src/lib/deck.svelte.ts`)**: Add `sleeping` status kind, `setTabSleeping`/`setGroupSleeping`, per-group defaults recording in `addTab`, and `sleepTab`/`sleepGroup`/`sleepInactive`/`wakeTab` on `Deck`.
- **UI (`src/lib/components/StatusMark.svelte`, `src/lib/components/TabRow.svelte`, `src/lib/components/Rail.svelte`, `src/lib/components/Picker.svelte`)**: Render sleeping state, add Sleep/Wake menu actions, and preselect group defaults in Picker.
- **E2E tests (`e2e/rail.spec.ts`, `e2e/picker.spec.ts`)**: Cover sleeping/waking tabs and groups, restart persistence of sleeping tabs, and group-default preselection in Picker.
