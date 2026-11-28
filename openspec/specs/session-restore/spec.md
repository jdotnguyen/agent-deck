# session-restore Specification

## Purpose
Brings the user's open sessions back after the app closes, crashes or the PC restarts, apart from the ones the user ended, and makes sure nothing left over from the previous run keeps holding memory.

## Requirements

### Requirement: Open sessions are saved as they change
The app SHALL save every tab and group (agent, folder, model, effort, title, group, order, the agent's session id once known, and whether the session is to be restored) each time one of them changes. A crash SHALL lose at most the last second of changes.

#### Scenario: Crash after opening a tab
- **WHEN** the user opens a tab and the app crashes two seconds later
- **THEN** the tab is there on the next launch

#### Scenario: Interrupted save
- **WHEN** the app is killed in the middle of saving
- **THEN** the next launch reads the last complete save, never a half-written one

### Requirement: Leftovers from the last run are cleaned up on launch
On launch, before starting any session, the app SHALL end every process recorded by its previous run that is still running, along with the processes those started. It SHALL only end processes it can confirm it started itself.

#### Scenario: Agent survived a crash
- **WHEN** the app starts and a Codex process it started in its previous run is still running
- **THEN** that process and its children are ended before any tab starts

#### Scenario: Process id reused
- **WHEN** a recorded process id now belongs to a different program, started after the app's previous run
- **THEN** the app leaves that program alone

#### Scenario: Sessions outside the app
- **WHEN** the user has Claude Code running in Windows Terminal, outside the app
- **THEN** the app never ends it

### Requirement: Sessions come back on launch
On launch, the app SHALL show every saved tab in its group and order, and start each session that is to be restored again, continuing the agent's own conversation where possible. It SHALL NOT show the new-tab picker for restored tabs.

#### Scenario: Restart after closing the app
- **WHEN** the user closes the app with four agent tabs running and opens it again
- **THEN** the same four tabs appear in the same groups and order, and each one resumes its own conversation

#### Scenario: Restart after a reboot
- **WHEN** the PC restarts and the user opens the app
- **THEN** the sessions come back the same way as after a normal close

#### Scenario: No conversation yet
- **WHEN** a restored tab's agent never got a prompt, so it has no conversation to resume
- **THEN** the tab starts that agent fresh with the same folder, model and effort

#### Scenario: Conversation can no longer be resumed
- **WHEN** a restored tab's agent reports that the saved conversation does not exist
- **THEN** the tab shows that, with a choice to start fresh or close the tab

### Requirement: Sessions the user ended stay ended
A session the user ended SHALL NOT be restored on the next launch. A session counts as ended by the user if they closed its tab, or if its program exited on its own with exit code 0.

#### Scenario: User ran exit
- **WHEN** the user types `/exit` in a Claude Code tab, leaves the ended tab open, and restarts the app
- **THEN** that tab is gone after the restart and the other tabs come back

#### Scenario: Agent failed
- **WHEN** an agent exited with a non-zero code before the app closed
- **THEN** that tab comes back after the restart and starts again

### Requirement: Restored sessions start one after another
The app SHALL start restored sessions one at a time, beginning with the tab that was last visible, so a launch with many tabs does not spike memory and CPU all at once.

#### Scenario: Ten tabs restored
- **WHEN** the app restores ten tabs
- **THEN** the last-visible tab starts first and the others start in turn, each shown as starting until its program runs

### Requirement: Only one copy of the app runs
Starting the app while it is already running SHALL bring the running window forward and not start a second copy, so a second copy can never clean up the first one's sessions.

#### Scenario: Launched twice
- **WHEN** the user starts the app while it is already open
- **THEN** the open window comes to the front and no session is ended or started

### Requirement: Sleeping tabs stay asleep across restarts
When the app restarts, tabs saved as sleeping SHALL remain in the rail in the sleeping state without starting their CLI processes until the user wakes them.

#### Scenario: Restart with one awake tab and one sleeping tab
- **WHEN** the app launches with tab `a` awake and tab `b` marked `sleeping: true`
- **THEN** both tabs appear in the rail, only tab `a` is scheduled to start, and tab `b` stays sleeping until clicked
