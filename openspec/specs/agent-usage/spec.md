# agent-usage Specification

## Purpose
Keeps each agent's usage limits (5-hour and weekly windows, and Antigravity's two model pools) up to date without spending any model usage, so the user can see how much room each agent has left.

## Requirements

### Requirement: Limits are fetched without calling a model
The app SHALL read each installed agent's limits through that CLI's own usage command, and never by sending a prompt to a model.

#### Scenario: Fetch on launch
- **WHEN** the app starts with all three CLIs installed
- **THEN** it fetches each agent's limits in the background, and no model request is made

#### Scenario: Usage command not recognised
- **WHEN** an agent's CLI answers the usage command with something the app cannot read
- **THEN** that agent's limits show as unavailable with a short reason, and the rest of the app works normally

### Requirement: Limits stay fresh
The app SHALL fetch limits again every 10 minutes and whenever the picker opens if the last fetch is older than 2 minutes. A limit whose reset time has passed SHALL count as 0% used until the next fetch.

#### Scenario: Reset time passes
- **WHEN** Claude Code's 5-hour limit was at 80% with a reset at 3:00 pm, and it is now 3:01 pm
- **THEN** it shows as 0% used until the next fetch

### Requirement: Last known limits survive a restart
The app SHALL keep the last fetched limits with their fetch time, and show them, marked with their age, until a new fetch succeeds.

#### Scenario: Launch while offline
- **WHEN** the app starts and every fetch fails
- **THEN** the last known limits are shown with how old they are

### Requirement: Limits are visible in the app
The app SHALL show each agent's 5-hour and weekly use, with reset times, in a compact strip at the bottom of the tab rail. Hovering the strip SHALL show the details, including Antigravity's separate pools and any model-specific weekly limits.

#### Scenario: Glance at the strip
- **WHEN** the user looks at the strip
- **THEN** each installed agent shows two bars, 5-hour and weekly, coloured by how full they are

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
