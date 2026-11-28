# Spec Delta

## ADDED Requirements

### Requirement: Groups remember their preferred agent, model, and effort
Opening an agent tab in a group SHALL record that agent, model, and effort as the group's defaults. When the new-tab picker opens for that group (or the user switches the Group field to it), the picker SHALL preselect the group's default agent (if installed), model, and effort.

#### Scenario: Picker preselects the group's remembered defaults
- **WHEN** the user opens a Claude Code tab with model `sonnet` and effort `high` in group `js-fps`, and later clicks `+` on `js-fps`
- **THEN** the picker opens with Claude Code, model `sonnet`, and effort `high` preselected even when another agent has more quota room
