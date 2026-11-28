# Tasks

## 1. Pure-Rust Git Branch Reader

- [x] 1.1 Add `git_branch(folder)` and `#[tauri::command(async)] git_branches(folders)` in `src-tauri/src/repos.rs`, register `repos::git_branches` in `src-tauri/src/main.rs`, and add Rust unit tests covering normal repos, worktree `.git` pointer files, detached HEADs, and non-git folders; verify with `cargo test --manifest-path src-tauri/Cargo.toml repos::`.

## 2. Frontend Branch Pill & Alert Chime

- [x] 2.1 Create `src/lib/alerts.ts` (`playChime`, `loadMuted`, `saveMuted`), add `gitBranches` to `src/lib/backend.ts`, wire `branches`, `refreshBranches()`, `muted`, `toggleMuted()`, and chime-on-mark in `src/lib/deck.svelte.ts`, refresh branches on window `focus` in `src/App.svelte`, and render the git branch pill and mute toggle button in `src/lib/components/Rail.svelte`.

## 3. E2E Tests & Full Verification

- [x] 3.1 Update `e2e/harness.ts` (`branches` scenario + `git_branches` IPC handler) and add Playwright tests in `e2e/rail.spec.ts` covering the git branch pill and mute toggle persistence, then run `cargo test --manifest-path src-tauri/Cargo.toml`, `npm run check`, `npm test`, and `npx playwright test`.
