# Spec Delta

## ADDED Requirements

### Requirement: Sleeping tabs stay asleep across restarts
When the app restarts, tabs saved as sleeping SHALL remain in the rail in the sleeping state without starting their CLI processes until the user wakes them.

#### Scenario: Restart with one awake tab and one sleeping tab
- **WHEN** the app launches with tab `a` awake and tab `b` marked `sleeping: true`
- **THEN** both tabs appear in the rail, only tab `a` is scheduled to start, and tab `b` stays sleeping until clicked
