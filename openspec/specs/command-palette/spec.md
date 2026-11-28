# command-palette Specification

## Purpose

Provides a keyboard-driven `Ctrl+K` command palette that fuzzy-searches open tabs, groups, recent projects, and workspace actions so users can navigate and act without touching the mouse.

## Requirements

### Requirement: Open and filter the command palette with Ctrl+K
Pressing `Ctrl+K` while no other dialog is open SHALL open the command palette with focus in its search input. Typing SHALL filter open tabs, groups, recent projects, and workspace actions using case-insensitive matching; ArrowUp/ArrowDown SHALL move the selection, Enter SHALL run the selected item and close the palette, and Escape SHALL close it and return focus to the terminal.

#### Scenario: Jump to a tab by name
- **WHEN** the user presses `Ctrl+K`, types `Review`, and presses `Enter`
- **THEN** the `Review` tab becomes active and the palette closes

#### Scenario: Run a workspace action from the palette
- **WHEN** the user presses `Ctrl+K`, types `Sleep inactive`, and presses `Enter`
- **THEN** every awake tab other than the active tab is put to sleep and the palette closes

#### Scenario: Launch a new tab in a recent project from the palette
- **WHEN** the user presses `Ctrl+K`, selects a recent project entry, and presses `Enter`
- **THEN** the new-tab picker opens with that project preselected
