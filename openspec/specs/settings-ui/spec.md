# settings-ui Specification

## Purpose

Lets users view, edit, and atomically persist core workspace settings (`clearAt`, `lowQuota`, `scrollback`, and quick-command HUD `snippets`) from inside the app with immediate live effect.

## Requirements

### Requirement: Open and edit settings in a modal
The user SHALL be able to open the Settings modal from the rail header button, `Ctrl+,`, or the `Ctrl+K` command palette. The modal SHALL display the current values for `clearAt`, `lowQuota`, `scrollback`, and quick-command `snippets`, allow adding/editing/removing snippets, and close cleanly on `Cancel` or `Escape` without saving.

#### Scenario: Open settings via Ctrl+, and cancel
- **WHEN** the user presses `Ctrl+,`, changes `Clear context cue (%)` to `65`, and presses `Escape`
- **THEN** the modal closes without saving and the previous settings remain active

### Requirement: Saving settings persists atomically and applies immediately
Clicking `Save` in the Settings modal SHALL persist `scrollback`, `lowQuota`, `clearAt`, and non-empty `snippets` atomically to `settings.json` (preserving unrelated fields like `flags` and `programs`) and apply them immediately to the live UI without restarting.

#### Scenario: Save new clear threshold and custom snippet
- **WHEN** the user opens Settings, sets `Clear context cue (%)` to `60`, adds a snippet `{ label: "/plan", command: "/plan" }`, and clicks `Save`
- **THEN** `settings_save` is called with the updated settings, the modal closes, and the Session HUD immediately displays the `/plan` snippet button and uses `60%` for the clear recommendation
