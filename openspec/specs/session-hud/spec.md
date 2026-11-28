# session-hud Specification

## Purpose

Shows each agent tab's live model name, effort level, and deterministic context-window usage above the terminal, and cues the user to clear the conversation when context fills past a configurable threshold.

## Requirements

### Requirement: Display agent, model, and effort in a session HUD
For every non-shell tab, the app SHALL display a compact HUD bar above the terminal showing the tab's agent, effective model name, and effective effort level (preferring live transcript metadata, then tab overrides, then the CLI's configured default). Shell tabs SHALL NOT show the HUD.

#### Scenario: Claude Code tab with explicit model and effort
- **WHEN** a Claude Code tab is open with model `sonnet` and effort `high`
- **THEN** the HUD shows Claude Code, `sonnet`, and effort `high`

#### Scenario: Live model update from transcript
- **WHEN** a Claude Code tab started with the CLI's default model receives telemetry reporting `claude-sonnet-5-5`
- **THEN** the HUD displays `claude-sonnet-5-5` without requiring a tab restart

#### Scenario: Antigravity model with embedded effort
- **WHEN** an Antigravity tab reports model `gemini-4-neon-medium`
- **THEN** the HUD displays the model name and effort `medium` cleanly

#### Scenario: Shell tab hides HUD
- **WHEN** a shell tab running a project action is active
- **THEN** no session HUD bar is shown above the terminal

### Requirement: Measure context window usage deterministically
The app SHALL compute each agent tab's context-window usage from its local session transcript on turn completion without polling timers, and display the used tokens, window size, and percentage fill in the HUD.

#### Scenario: Claude Code transcript reports token usage
- **WHEN** a Claude Code turn finishes and its session JSONL tail records `input_tokens: 1000`, `cache_creation_input_tokens: 5000`, `cache_read_input_tokens: 124000`, and `output_tokens: 2000`
- **THEN** the HUD reports `132k / 200k (66%)`

#### Scenario: Codex transcript reports token count and context window
- **WHEN** a Codex turn finishes and its rollout JSONL tail records `last_token_usage.input_tokens: 110000`, `output_tokens: 2000`, and `model_context_window: 475000`
- **THEN** the HUD reports `112k / 475k (24%)`

#### Scenario: Antigravity transcript reports token usage
- **WHEN** an Antigravity turn finishes and its transcript JSONL tail records `input_tokens: 10000`, `cache_read_tokens: 140000`, and `output_tokens: 1000` for a Gemini model
- **THEN** the HUD reports `151k / 1.0M (15%)`

### Requirement: Cue when to clear and provide a one-click reset action
When a tab's context fill reaches or exceeds the configured `clearAt` threshold (75% by default), the HUD SHALL highlight the context meter and display a clear-conversation cue. Clicking the HUD's clear button SHALL send the agent's reset command (`/clear` for Claude Code and Antigravity, `/new` for Codex) to the tab's terminal and return keyboard focus to the terminal.

#### Scenario: Context crosses the clear threshold
- **WHEN** a Claude Code tab's context usage reaches 78% with `clearAt` set to 75
- **THEN** the HUD highlights the meter in its alert state and displays the clear recommendation alongside the `/clear` button

#### Scenario: Clicking the clear button sends the agent's command
- **WHEN** the user clicks `/clear` on a Claude Code tab (or `/new` on a Codex tab)
- **THEN** `/clear\r` (or `/new\r`) is written to that tab's terminal and keyboard focus returns to the terminal

### Requirement: Send quick-command snippets from the session HUD
The session HUD SHALL render configurable quick-command snippet buttons (defaulting to `/compact`) beside the clear button for running agent tabs. Clicking a snippet button SHALL write its command followed by a carriage return to the active tab's terminal and return focus to the terminal.

#### Scenario: Clicking a snippet sends the command to the terminal
- **WHEN** the user clicks the `/compact` snippet button on a running Claude Code tab
- **THEN** `/compact\r` is written to that tab's terminal and keyboard focus returns to the terminal
