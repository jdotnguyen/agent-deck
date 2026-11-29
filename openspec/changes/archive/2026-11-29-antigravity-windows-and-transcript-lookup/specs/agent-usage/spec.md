# Spec Delta

## ADDED Requirements

### Requirement: Antigravity models draw on one pool everywhere
The app SHALL put an Antigravity model in the "Claude and GPT" pool when its id contains `claude` or `gpt`, ignoring case, and in the Gemini pool otherwise. The usage strip and the low-quota warning SHALL use this same rule.

#### Scenario: Claude model counts toward the Claude and GPT pool
- **WHEN** Antigravity's default model is `claude-opus-5-5-high`
- **THEN** the strip's Antigravity bars show the "Claude and GPT" pool's limits

#### Scenario: A prefixed id is matched the same in both places
- **WHEN** the user picks Antigravity model `anthropic/claude-sonnet-5-5` and the "Claude and GPT" pool is over the low-quota threshold
- **THEN** the picker warns about that pool, the same pool the strip shows when that model is Antigravity's default

#### Scenario: Gemini model counts toward the Gemini pool
- **WHEN** the user picks Antigravity model `gemini-4-neon-medium`
- **THEN** only the Gemini pool's limits are checked against the low-quota threshold
