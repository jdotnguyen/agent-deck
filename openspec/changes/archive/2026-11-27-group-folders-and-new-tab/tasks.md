# Tasks

## 1. Rail Model & State Wiring

- [x] 1.1 Add `setGroupRepo(rail, id, repo)` and optional `group?: string | null` support on `NewTab` / `addTab()` in `src/lib/rail.ts` (falling back to `groupForRepo` when `spec.group` is omitted or missing, and expanding the target group), and add unit tests in `src/lib/rail.test.ts` covering folder assignment/change/clear and explicit group placement; verify with `npm test` (Vitest).
- [x] 1.2 Update `Deck.picker` and `Deck.openPicker(group)` in `src/lib/deck.svelte.ts` to carry `{ folder, group }`, and wire `group={deck.picker.group}` in `src/App.svelte`; verify TypeScript/Svelte type-checking passes with `npm run check`.

## 2. Group Header `+` Button & Folder Assignment UI

- [x] 2.1 Update `src/lib/components/Rail.svelte` to render a `+` button (`aria-label="New tab in {group.name}"`) beside `⋯` on every group header, always include `New tab` in the group menu, show the bound folder path in the header tooltip when assigned, and add `Set folder…` / `Change folder…` and `Clear folder` menu items backed by `backend.browseFolder` and `model.setGroupRepo`; add Playwright tests in `e2e/rail.spec.ts` covering folder assignment, change, clear, and clicking `+` on both foldered and folderless groups, and verify with `npx playwright test e2e/rail.spec.ts`.

## 3. Target Group Selection in the New-Tab Picker

- [x] 3.1 Update `src/lib/components/Picker.svelte` to accept `group: string | null`, add a `Group` `<select>` defaulting to that group (or `Auto (by repo)` when null), sync the folder selection when switching to a group that has an assigned folder (adding it to `others` if outside `repos`), and pass `group: targetGroup || null` from both `start()` and `runAction()`; add Playwright tests in `e2e/picker.spec.ts` covering default group placement, overriding to another group, folderless group picker flow, and top `+ New tab` automatic grouping, and verify with `npx playwright test e2e/picker.spec.ts`.

## 4. Full Verification

- [x] 4.1 Run the full frontend check and test suite (`npm run check && npm test && npx playwright test`) and verify all unit and E2E tests pass with zero regressions.
