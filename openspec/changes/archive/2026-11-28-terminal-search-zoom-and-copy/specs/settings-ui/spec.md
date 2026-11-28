# Spec Delta

## ADDED Requirements

### Requirement: Configure terminal font size in Settings
The Settings modal SHALL include a `Terminal font size (px)` field (clamped `9..=28`, default `14`) that persists to `settings.json` and updates open terminals immediately on Save.

#### Scenario: Update font size from Settings modal
- **WHEN** the user opens Settings, changes `Terminal font size (px)` to `16`, and clicks `Save`
- **THEN** `settings_save` persists `fontSize: 16` and open terminals update to `16px`
