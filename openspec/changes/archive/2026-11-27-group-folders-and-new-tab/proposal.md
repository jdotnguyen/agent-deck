# Proposal

## Why

Manually created groups in the rail currently have no way to be assigned a folder after creation, and opening a new tab inside a group is hidden behind the `⋯` menu and unavailable for groups without a folder. Making group folders editable and putting a `+` button directly on each group header—while letting the picker default to that group and still allow choosing another group or folder—makes organizing multi-agent work across projects much faster and more predictable.

## What Changes

- **Assign and change group folders**: Add actions to each group's menu to set, change, or clear the group's assigned folder (`Group.repo`), using the system folder picker and persisting across restarts.
- **Direct `+` button on group headers**: Show a `+` button on every group header in the left rail (regardless of whether the group has a folder assigned) that opens the new-tab picker targeting that group.
- **Target group selection in the new-tab picker**: Add a Group field to the new-tab picker so users can confirm or change which group the new tab joins:
  - When opened from a group's `+` button (or group menu `New tab`), default the target group to that group and preselect its assigned folder if it has one (while still allowing the user to pick or browse to any folder, or switch to another group).
  - When opened from the top `+ New tab` button or `Ctrl+Shift+T`, default to matching the chosen folder's group (creating one if needed), while still allowing the user to pick an existing group.
- **Explicit group placement**: Update tab creation so an explicitly chosen group takes precedence over automatic repo-to-group matching, and keep the group's folder unchanged unless the user explicitly assigns it.

## Capabilities

### New Capabilities

<!-- None: this change extends existing rail group management and new-tab launcher capabilities. -->

### Modified Capabilities

- `tab-groups`: Groups can have their folder assigned, changed, or cleared; every group header exposes a `+` action to add a tab underneath it; tabs can be created directly in an explicitly chosen group.
- `new-tab-launcher`: The picker accepts an optional target group, defaults to that group when launched from a group header/menu, lets the user pick a different group or folder, and opens normally even when the source group has no assigned folder.

## Impact

- **Frontend state & rail model**: `src/lib/rail.ts`, `src/lib/deck.svelte.ts`, `src/lib/types.ts` (if needed). No Rust/backend schema changes required because `Group.repo: Option<PathBuf>` is already serialized in `state.json`.
- **UI components**: `src/lib/components/Rail.svelte`, `src/lib/components/Picker.svelte`, `src/App.svelte`.
- **Tests**: Unit tests in `src/lib/rail.test.ts` and Playwright E2E tests in `e2e/rail.spec.ts` and `e2e/picker.spec.ts`.
