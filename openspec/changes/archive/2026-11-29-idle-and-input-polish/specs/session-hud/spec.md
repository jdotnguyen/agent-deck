# Spec Delta

## MODIFIED Requirements

### Requirement: Measure context window usage deterministically
The app SHALL compute each agent tab's context-window usage from its local session transcript and display the used tokens, window size, and percentage fill in the HUD. It SHALL do so when a turn completes, after each tool call the agent reports while a turn runs, and at least every 10 seconds while a turn runs. A transcript that has not changed since the last read SHALL NOT be read again, and a newer reading SHALL never be replaced by an older one.

#### Scenario: Claude Code transcript reports token usage
- **WHEN** a Claude Code turn on `claude-sonnet-5-5` finishes and its session JSONL tail records `input_tokens: 1000`, `cache_creation_input_tokens: 5000`, `cache_read_input_tokens: 124000`, and `output_tokens: 2000`
- **THEN** the HUD reports `132k / 1.0M (13%)`

#### Scenario: Older Claude model keeps a 200k window
- **WHEN** a Claude Code turn on `claude-sonnet-4-5` finishes with 132k tokens used and no `[1m]` model was picked
- **THEN** the HUD reports `132k / 200k (66%)`

#### Scenario: Codex transcript reports token count and context window
- **WHEN** a Codex turn finishes and its rollout JSONL tail records `last_token_usage.input_tokens: 110000`, `output_tokens: 2000`, and `model_context_window: 475000`
- **THEN** the HUD reports `112k / 475k (24%)`

#### Scenario: Antigravity transcript reports token usage
- **WHEN** an Antigravity turn finishes and its transcript JSONL tail records `input_tokens: 10000`, `cache_read_tokens: 140000`, and `output_tokens: 1000` for a Gemini model
- **THEN** the HUD reports `151k / 1.0M (15%)`

#### Scenario: Antigravity running a current Claude model
- **WHEN** an Antigravity turn on `claude-opus-5-5-high` finishes with 151k tokens used
- **THEN** the HUD reports `151k / 1.0M (15%)`

#### Scenario: Antigravity running an older Claude model
- **WHEN** an Antigravity turn on `claude-sonnet-4-5-high` finishes with 151k tokens used
- **THEN** the HUD reports `151k / 200k (76%)`

#### Scenario: Antigravity running a GPT model
- **WHEN** an Antigravity turn on `gpt-oss-120b-medium` finishes with 100k tokens used
- **THEN** the HUD reports `100k / 200k (50%)`

#### Scenario: Usage past 200k is never shown over full
- **WHEN** an Antigravity turn on a Claude or GPT model that would get a 200k window finishes with 250k tokens used
- **THEN** the HUD reports `250k / 1.0M (25%)`

#### Scenario: Meter moves after a tool call mid-turn
- **WHEN** a Claude Code turn is still running and a tool call completes, after which the transcript tail records 300k tokens used on `claude-opus-5-5`
- **THEN** the HUD reports `300k / 1.0M (30%)` before the turn finishes

#### Scenario: Agent without tool reports still updates while running
- **WHEN** an Antigravity turn has been running for 10 seconds and its transcript has grown since the last reading
- **THEN** the HUD shows the usage from the new transcript tail without waiting for the turn to finish

#### Scenario: Unchanged transcript is not reread
- **WHEN** a turn is running and the tab's transcript has the same length and modified time as at the last reading
- **THEN** the periodic check does not read the transcript and the HUD keeps its reading

#### Scenario: Idle tabs are not checked
- **WHEN** every agent tab's turn has finished or is waiting for the user
- **THEN** no periodic transcript checks happen until a turn runs again
