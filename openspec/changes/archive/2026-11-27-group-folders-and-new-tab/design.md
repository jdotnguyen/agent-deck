# Design

## Context

See `proposal.md` for motivation. In the current codebase:
- `Group` (`src/lib/types.ts` and `src-tauri/src/state.rs`) already has `repo: string | null` (`Option<PathBuf>` in Rust), which is persisted in `state.json`.
- `Rail.svelte` creates empty groups with `repo: null`, hides `New tab` inside the `⋯` context menu, omits `New tab` when `group.repo == null`, and provides no way to assign or clear `group.repo`.
- `Deck.openPicker(group)` passes only `{ folder }` to `Picker.svelte`, and `rail.ts`'s `addTab()` always routes new tabs via `groupForRepo(groups, spec.folder, newId)` rather than honoring a chosen target group.

## Goals / Non-Goals

**Goals:**
- Reuse `Group.repo` to persist assigned group folders with zero Rust backend or `state.json` schema changes.
- Expose a direct `+` button on every group header in `Rail.svelte` and `Set folder…` / `Change folder…` / `Clear folder` actions in the group menu.
- Let `Picker.svelte` target a specific group (defaulting to the source group when opened from a group header/menu, or automatic repo-based grouping when opened from the top `+ New tab` / `Ctrl+Shift+T`) while allowing the user to override both the target group and the folder.
- Keep `rail.ts` pure and thoroughly unit-tested, and cover the UI flows in Playwright E2E tests.

**Non-Goals:**
- Replacing the repo list in top `+ New tab` with a recent-projects list (will be proposed separately).
- Per-group default agent, model, or effort settings.
- Auto-mutating a group's `repo` when a tab is created in a folderless group.

## Decisions

### 1. Reuse `Group.repo` via a pure `setGroupRepo` helper
`Group.repo` is already serialized by `state_save` and restored by `app_load`. Adding `setGroupRepo(rail, id, repo: string | null): Rail` in `src/lib/rail.ts` reuses the existing persistence pipeline without touching Rust.
- **Alternative considered**: Adding a separate `folder` field on `Group`. Rejected because `repo` already represents the group's folder path and `state.json` compatibility stays intact.

### 2. Explicit folder assignment in the group menu (no silent auto-assignment)
Group menus will show:
- `New tab` (always available, even when `group.repo == null`)
- `Set folder…` (when `group.repo == null`) or `Change folder…` and `Clear folder` (when `group.repo != null`)
- `Rename`
- `Delete group`

Choosing `Set folder…` / `Change folder…` calls `backend.browseFolder(group.repo ?? '')` and updates the group via `setGroupRepo`. Clicking `+` on a folderless group opens the picker normally and places the new tab in that group without silently mutating `group.repo`.
- **Alternative considered**: Automatically assigning the first tab's folder to a folderless group. Rejected because users may intentionally use a custom group (e.g., "Scratch" or "Review") for tabs from different folders.

### 3. Group header `+` button layout and visibility
In `Rail.svelte`, place a `+` `<button>` directly beside the `⋯` button inside `.header` with `aria-label="New tab in {group.name}"` and `title="New tab in {group.name}"`. Match the `.more` styling (compact icon button, revealed on `.header:hover` and `:focus-visible`, with `group.repo` shown in the group header tooltip/title when assigned so users can inspect the bound folder without adding visual clutter).
- **Alternative considered**: Always showing `+` at full opacity on every row. Keeping hover/focus-visible opacity (matching `.more` and `.close`) preserves the rail's calm visual density while remaining keyboard-accessible.

### 4. Picker state and `Group` selector
Change `Deck.picker` from `{ folder: string | null } | null` to `{ folder: string | null; group: string | null } | null`:
- `openPicker(group: string | null = null)` sets `{ folder: model.startFolder(this.rail, group), group }`.
- `App.svelte` passes `from={deck.picker.folder}` and `group={deck.picker.group}` to `Picker.svelte`.
- `Picker.svelte` adds a `Group` `<select id="picker-group">` field with:
  - `<option value="">Auto (by repo)</option>`
  - One `<option value={g.id}>{g.name}</option>` per group in `deck.rail.groups`.
- Initial `targetGroup` is `group ?? ''`.
- When the user changes `targetGroup` to a group that has a non-null `repo`, update `folder` to that group's `repo` (adding it to `others` if not already in `repos` so `<select>` displays it cleanly). If the user switches to `Auto (by repo)` or a folderless group, leave `folder` as-is.
- Both `start()` (agent tab) and `runAction()` (project-action shell tab) pass `group: targetGroup || null` to `deck.openTab(...)`.

### 5. Explicit group placement in `rail.ts`
Extend `NewTab` with `group?: string | null`. In `addTab(rail, spec, newId)`:
- If `spec.group` is provided and exists in `rail.groups`, place the new tab in `spec.group`.
- Otherwise, fall back to `groupForRepo(groups, spec.folder, newId)`.
- In both cases, expand the target group and set the new tab as `activeTab`.

## Risks / Trade-offs

- **Two groups assigned the same folder**: If a user manually assigns `C:\repos\js-fps` to a second group, automatic `Auto (by repo)` placement (`groupForRepo`) matches the first group with that `repo`, while each group's `+` button targets its own group ID explicitly. → Acceptable and predictable.
- **Folderless group when `startFolder` falls back to active tab**: Today `startFolder(rail, from)` checks `group?.repo ?? active?.folder ?? null`, so opening `+` on a folderless group still conveniently defaults the folder dropdown to the active tab's folder (or first repo if none) while targeting the clicked group. → Verify in tests that `folder` is still freely changeable via the dropdown or `Browse…`.
