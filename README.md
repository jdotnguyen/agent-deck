# agent-deck

A lightweight Windows desktop session manager and terminal workspace for CLI coding agents (Claude Code, Codex, and Antigravity). Runs sessions in grouped vertical tabs with live status indicators, quota/usage visibility, and automatic session restore across restarts. Built with Tauri 2, Rust, Svelte 5, and xterm.js. Specs live in `openspec/specs/`.

Claude Code tabs in a three.js project (a `package.json` in the tab's folder, or above it in the same repository, that depends on `three`) start with the `parallax-threejs@synced` plugin on. All other Claude Code tabs start with it off.

## Requirements

- Windows 11 with WebView2
- Node.js 22.12 or later
- Rust (stable, `x86_64-pc-windows-msvc`) from rustup
- Visual Studio 2022 or 2026, or its Build Tools, with "Desktop development with C++"

A shell opened before rustup was installed doesn't have `%USERPROFILE%\.cargo\bin` on its PATH.

## Build

```sh
npm ci
npm run build                                          # type check, then bundle the page into dist/
cargo build --manifest-path src-tauri/Cargo.toml       # agent-deck.exe and deck-hook.exe
npm run tauri build                                    # the release app and its installer
```

A plain `cargo build` makes a development build, which loads the page from the Vite dev server. Only `npm run tauri build` makes an app that carries its own page.

## Test

```sh
npm test              # frontend tests (Vitest), src/**/*.test.ts
npm run test:ui       # the page in headless Edge (Playwright), e2e/*.spec.ts
npm run test:rust     # Rust tests (cargo test)
npm run test:restore  # the built app, hidden, through launch, kill, relaunch and close
npm run check         # Svelte and TypeScript type check
```

`test:ui` uses the Edge already on the PC, so Playwright needs no browser download. It starts its own Vite server on port 1431 and loads `e2e/harness.html`, which runs the page with a stand-in for the backend.

`test:restore` builds the page, then a debug app that carries it (`--features custom-protocol`), and runs `src-tauri/tests/restore.rs` with stand-in agents. Under plain `test:rust` that test is skipped. The memory measurement in the same file runs only when asked (`docs/manual-checks.md`, "Memory").

## No visible windows

Building and testing never open a window on the desktop.

- Never open Windows Terminal windows or panes to test anything. The user's own sessions run there, and opening panes has crashed their windows.
- Don't open the real app window, which means no `npm run tauri dev` and no running `agent-deck.exe`, unless the user has agreed to it.
- Test Rust code in-process with `cargo test`. Terminal and process tests start `cmd /c`, `powershell -NoProfile` or `ping` children directly.
- Only a test may run the built app, and only hidden: a debug build with `AGENT_DECK_TEST_HIDDEN` set shows no window (see `src-tauri/tests/single_instance.rs` and `restore.rs`).
- Test the frontend with Vitest, and with headless Playwright against the Vite dev server with Tauri's IPC mocked.
- Put checks that need the real window in `docs/manual-checks.md`.
