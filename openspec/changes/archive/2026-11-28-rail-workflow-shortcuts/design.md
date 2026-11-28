# Design

## Context

See `proposal.md` for motivation. `rail.ts` already defines `URGENCY` and `railOrder`, `Deck.sleepInactive()` already iterates non-active tabs, and `Rail.svelte` already renders tab and group menus.

## Goals / Non-Goals

**Goals:**
- Pure, unit-tested `nextUrgentTab` and `setTabPinned` helpers in `rail.ts`.
- Backward-compatible `Tab.pinned` (`#[serde(default)]`) in `state.rs`.
- Zero background processes or polling; `open_folder` runs only on explicit user click.

**Non-Goals:**
- Pinning tabs globally across groups (tabs stay inside their group, sorted at the top of that group when pinned).

## Decisions

### 1. `nextUrgentTab` priority & cycling
Given `railOrder(rail)` rotated to start immediately after `rail.activeTab`:
1. First tab with `status === 'waiting'`
2. Else first tab with `status === 'failed'`
3. Else first tab with `marked && status === 'finished'`
Returns `null` if none match.

### 2. `setTabPinned` placement
When setting `pinned: true` on a tab, move it before the first unpinned tab in its group so pinned tabs stay grouped at the top; unpinning keeps its current slot (or moves after the last pinned tab).

### 3. `open_folder` command
`std::process::Command::new("explorer").arg(&folder).spawn()` on Windows (non-blocking, returns error string if spawn fails).

## Risks / Trade-offs

- **Duplicating a shell tab**: Copies `command` and `title`, starting a fresh shell running the same project action. → Works cleanly for both agent and shell tabs.
