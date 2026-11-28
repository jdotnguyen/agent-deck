# Spec Delta

## ADDED Requirements

### Requirement: Pick the project
The picker SHALL list recently opened project folders (most recent first, persisted across restarts) and allow browsing to any folder. Opening a tab or assigning a folder to a group SHALL move that folder to the top of the recent list. When the picker opens from a group with an assigned folder, it SHALL preselect that folder; when opened from a group without one, it SHALL still open normally and allow choosing a recent project or browsing.

#### Scenario: Lists recent projects in recency order
- **WHEN** the user opens the top `+ New tab` picker after having opened tabs in `C:\repos\js-fps` and then `C:\work\api`
- **THEN** the project dropdown lists `api` first and `js-fps` second (not a root-folder directory scan), and persists that order across restarts

#### Scenario: No recent projects yet
- **WHEN** the user opens the picker with no saved recent projects and no preselected folder
- **THEN** the dropdown indicates no recent projects are available, `Start` stays disabled until a folder is chosen via `Browse…`, and choosing a folder enables `Start`

#### Scenario: Disambiguating duplicate folder names
- **WHEN** two recent projects share the same folder name (such as `C:\work\app` and `C:\personal\app`)
- **THEN** the dropdown distinguishes them by showing their full paths

#### Scenario: Opened from a group with an assigned folder
- **WHEN** the picker opens from a group assigned to `C:\repos\custom-app`
- **THEN** `C:\repos\custom-app` is preselected in the folder list even if it is not yet in the recent list

#### Scenario: Opened from a group without an assigned folder
- **WHEN** the picker opens from an empty group with no assigned folder
- **THEN** the picker opens with that group selected and lets the user pick any recent project or browse for a folder

## REMOVED Requirements

### Requirement: Pick the repo
**Reason**: Replaced by `Pick the project`, which lists recently opened projects across any drive or directory instead of scanning a single configured root folder for `.git` directories.
**Migration**: Existing tabs and group folders are automatically seeded into `recentFolders` on first load, and `Browse…` remains available for choosing any folder.
