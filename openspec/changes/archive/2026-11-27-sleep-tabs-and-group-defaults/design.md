# Design

## Context

See `proposal.md` for motivation. `Tab` and `Group` already round-trip between `src-tauri/src/state.rs` and `src/lib/types.ts` via `app_load` and `state_save`.

## Goals / Non-Goals

**Goals:**
- Free both OS CLI process RAM (`terminal_stop`) and browser xterm/scrollback RAM (`terminals.remove`) when a tab sleeps, while keeping its `session_id` intact in `state.json`.
- Ensure sleeping tabs do not boot on restart (`restore_plan` excludes `tab.sleeping` from `starts`).
- Automatically remember per-group `defaultAgent`, `defaultModel`, `defaultEffort` on `addTab` (for non-shell agents) with zero extra configuration UI.

**Non-Goals:**
- Automatic idle-timeout sleeping (explicit user control is more predictable and avoids killing long background tasks).
- Sleeping `shell` tabs? Shell tabs have no `session_id` to resume, so `Sleep` is offered on agent tabs (or waking a shell tab simply re-runs its command). Offering `Sleep` on all tabs and waking via `this.start(id, false)` works cleanly for both agent and shell tabs.

## Decisions

### 1. Backward-compatible fields on `State`
- `Tab.sleeping: bool` with `#[serde(default)]` (defaults to `false`).
- `Group.default_agent: Option<Agent>`, `default_model: Option<String>`, `default_effort: Option<String>` with `#[serde(default)]`.
- In `restore_plan`: retain tabs where `tab.restore` is true (including sleeping tabs), choose `active_tab` preferring an awake tab when the last active tab is sleeping (falling back to the saved active tab if all tabs are sleeping), and only emit `Start` entries for tabs where `!tab.sleeping`.

### 2. Sleep / Wake lifecycle in `Deck`
- `sleepTab(id)`: calls `backend.stopTerminal(id)`, `this.terminals.remove(id)`, sets `this.sessions[id] = { status: { kind: 'sleeping' }, marked: false, problem: null }`, and saves `model.setTabSleeping(this.rail, id, true)`.
- `wakeTab(id)`: saves `model.setTabSleeping(this.rail, id, false)` and calls `void this.start(id, false)`.
- `activate(id)`: if `tab.sleeping`, wakes it (setting active + `sleeping: false` in one `edit`) and calls `void this.start(id, false)`.
- `running(id)`: returns `false` for `ended`, `failed`, and `sleeping` so closing a sleeping tab needs no confirmation.

### 3. Group defaults in `rail.ts` and `Picker.svelte`
- `addTab()` updates the target group's `defaultAgent`, `defaultModel`, and `defaultEffort` whenever `spec.agent !== 'shell'`.
- `Picker.svelte` applies a group's defaults on initial load (when `group` is provided) and inside `pickGroup()` when the user switches `targetGroup`: if `defaultAgent` is installed, sets `chosen = defaultAgent` and fills `picks[defaultAgent] = { model: defaultModel ?? '', effort: defaultEffort ?? '' }`.

## Risks / Trade-offs

- **Sleeping the currently visible tab**: If the user sleeps the active tab, the terminal view is removed and a subtle sleeping state is shown until they switch tabs or click the tab to wake it (or we can show a "This tab is sleeping — click to wake" prompt in `TerminalPane`? Even simpler: `Banner.svelte` or `TerminalPane.svelte` can show a clean "Tab is sleeping" placeholder with a `Wake` button when the active tab is sleeping!). → Adding a lightweight sleeping overlay in `TerminalPane.svelte` makes sleeping the active tab feel intentional and polish-complete.
