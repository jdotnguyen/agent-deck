# Proposal

## Why

Running Claude Code, Codex and Antigravity side by side today means a PowerShell launcher (`ai-launcher.*` beside the `graphql-react` repos) that opens each CLI in its own Windows Terminal window. Nothing keeps track of those sessions: after a reboot or a closed window they have to be found and resumed one by one, and nothing shows which agent is waiting for an answer. A single light desktop app with grouped vertical tabs can hold every session in one place, bring them back after a restart, and clean up what the last run left behind.

## What Changes

- New desktop app, Windows first, in this repository (currently empty).
- Each tab runs one agent CLI (or a plain shell for a project action) in an embedded terminal.
- A vertical tab rail on the left. Tabs sit in groups that can be created, renamed, coloured, collapsed and reordered, and tabs can be dragged between groups. New tabs join their repo's group by default.
- Tab status (running, waiting for you, finished, ended) shown on each tab and summed up on a collapsed group.
- Session restore: when the app starts, it ends any processes left over from its previous run, then starts every session again where it left off. The exceptions are sessions the user ended themselves (typed `exit`, `/exit` or similar, or closed the tab).
- A new-tab picker, shown only when the user opens a new tab: agent, repo, model, effort, resume-or-fresh, with the launcher's low-quota warning and a suggested alternative agent.
- Agent usage limits fetched without calling a model, using the same CLI commands as the launcher, for the picker's warning and a small display in the app.
- Carried over from the launcher: the repo list under a root folder, the per-agent launch flags, and project actions from a JSON file.
- Out of scope for this version: marking the user's own prompts in the terminal, split panes, macOS/Linux builds, and detailed status for Codex and Antigravity beyond what their output shows.

## Capabilities

### New Capabilities

- `terminal-sessions`: running an agent CLI or a shell inside a tab, with input, output, resizing, bounded scrollback and exit detection.
- `tab-groups`: the vertical tab rail, groups and their editing, ordering and drag and drop.
- `session-restore`: saving the open sessions, cleaning up processes left over from the last run, and starting sessions again on launch, apart from the ones the user ended.
- `new-tab-launcher`: the picker for agent, repo, model, effort and resume, including the low-quota warning.
- `agent-usage`: fetching and showing each agent's usage limits without calling a model.
- `agent-status`: working out whether a tab's agent is running, waiting for the user, finished or ended.

### Modified Capabilities

(none, since the repository has no specs yet)

## Impact

- New code: a Tauri 2 Rust backend for processes, terminals, state and usage fetches, and a TypeScript web frontend for the rail, terminals and picker.
- New toolchain on the PC: Rust (rustup, MSVC target) and the Visual Studio C++ Build Tools. Neither is installed yet, and the install needs admin.
- Reads, never writes, the CLIs' own files: `~/.claude/projects`, `~/.codex/sessions`, `~/.codex/models_cache.json`, `~/.gemini/antigravity-cli/...`.
- Writes its own state and settings under `%APPDATA%\agent-deck\`.
- Passes Claude Code an extra settings file with status hooks at launch, without changing the user's global Claude settings.
- The existing launcher stays as it is. This app replaces it in use, and nothing is removed.
