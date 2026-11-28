# Spec Delta

## ADDED Requirements

### Requirement: Optional alert chime when a tab newly needs attention
When alerts are unmuted and a tab newly transitions to `marked` in `waiting` or `failed` status, the app SHALL play a subtle notification chime. The rail header SHALL provide a mute toggle whose state persists across reloads.

#### Scenario: Muting and unmuting alerts
- **WHEN** the user clicks the mute toggle in the rail header
- **THEN** the toggle switches to muted (`aria-pressed="true"`), persists across reloads, and suppresses notification chimes until unmuted
