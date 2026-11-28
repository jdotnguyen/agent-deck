# Design

## Context

See `proposal.md` for motivation. `repos.rs` already handles disk reads off the main thread, `status::Tracker` already sets `marked = true` when a tab enters `waiting`/`failed` while the user is not looking at it, and `Rail.svelte` already renders group headers and the rail toolbar.

## Goals / Non-Goals

**Goals:**
- Pure-Rust `.git/HEAD` parsing supporting standard repos, worktrees (`.git` file with `gitdir:` pointer), and detached HEADs—zero subprocess spawns, zero polling timers.
- Zero-dependency Web Audio chime with safe fallback when `AudioContext` is absent/blocked (e.g., headless browsers).

**Non-Goals:**
- Full git status (dirty file counts, ahead/behind) which would require scanning the working tree or spawning `git.exe`.
- Native Windows Toast notifications requiring extra WinRT dependencies/AppUserModelID registration.

## Decisions

### 1. Direct `.git/HEAD` reader in `src-tauri/src/repos.rs`
`git_branch(folder: &Path) -> Option<String>`:
- Check `dot_git = folder.join(".git")`.
- If `dot_git.is_dir()`, read `dot_git.join("HEAD")`.
- If `dot_git.is_file()`, read its first line, strip `gitdir:`, resolve relative paths against `folder`, and read `<gitdir>/HEAD`.
- Trim `HEAD`: `ref: refs/heads/<branch>` -> `<branch>`; `ref: <other>` -> `<other>`; 7+ hex chars -> first 7 chars.
- Expose `git_branches(folders: Vec<PathBuf>) -> HashMap<String, String>` keyed by input path string (frontend normalizes keys with `folderKey`).

### 2. Event-driven branch refreshes
`Deck.refreshBranches()` runs only on:
- `boot()` (after `app_load`)
- `edit()` when the set of group `repo` paths changes
- `heardStatus()` when a tab finishes a turn (`status.kind === 'finished'`)
- `window` `focus` event in `App.svelte`

### 3. Web Audio chime & mute toggle
`src/lib/alerts.ts` exports `playChime(kind: 'waiting' | 'failed')`, `loadMuted()`, and `saveMuted(muted)` using `localStorage['agent-deck:muted']`. `Deck.heardStatus` calls `playChime` only on the `!wasMarked && marked` edge for `waiting` / `failed` when `!this.muted`.

## Risks / Trade-offs

- **Headless browser / autoplay policy**: `AudioContext` may be unavailable or suspended before user gesture. → Wrap `playChime` in `try { ... } catch {}` and close the context after the 150ms chime so it never throws or leaks audio nodes.
