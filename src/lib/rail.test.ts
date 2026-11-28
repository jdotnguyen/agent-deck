// One block per requirement of specs/tab-groups, with its scenario first.

import { describe, expect, test } from 'vitest';
import {
  addTab,
  closeTab,
  createGroup,
  deleteGroup,
  emptyRail,
  groupSummary,
  MAX_RECENT_FOLDERS,
  moveGroup,
  moveTab,
  nextUrgentTab,
  railFromState,
  railOrder,
  recordRecentFolder,
  renameGroup,
  renameTab,
  repoName,
  setActive,
  setCollapsed,
  setGroupColor,
  setGroupRepo,
  setGroupSleeping,
  setTabPinned,
  setTabSleeping,
  tabAt,
  tabsIn,
  type NewTab,
} from './rail.ts';
import type { Rail, StatusKind } from './types.ts';

const ROOT = 'C:\\Users\\me\\Documents\\Git\\graphql-react';
const FPS = `${ROOT}\\js-fps`;
const DECK = `${ROOT}\\agent-deck`;

function ids() {
  let next = 0;
  return () => `id${++next}`;
}

/** A rail with these tabs opened in turn. */
function opened(...specs: NewTab[]) {
  const newId = ids();
  let rail = emptyRail();
  const tabs = specs.map((spec) => {
    const result = addTab(rail, spec, newId);
    rail = result.rail;
    return result.tab;
  });
  return { rail, tabs, newId };
}

const claude = (folder: string): NewTab => ({ agent: 'claude', folder });
const codex = (folder: string): NewTab => ({ agent: 'codex', folder });
const order = (rail: Rail) => railOrder(rail).map((tab) => tab.id);
const names = (rail: Rail) => rail.groups.map((group) => group.name);

describe('Tabs sit in a vertical rail', () => {
  test('Several tabs open', () => {
    const { rail, tabs } = opened(claude(FPS), codex(FPS));
    expect(railOrder(rail)).toEqual(tabs);
    expect(tabs.map((tab) => [tab.agent, tab.title, repoName(tab.folder)])).toEqual([
      ['claude', 'Claude Code', 'js-fps'],
      ['codex', 'Codex', 'js-fps'],
    ]);
  });

  test('a repo is named by its last folder, whatever the separators', () => {
    expect(repoName(`${FPS}\\`)).toBe('js-fps');
    expect(repoName('C:/work/js-fps/')).toBe('js-fps');
    expect(repoName('C:\\')).toBe('C:');
  });
});

describe('Tabs belong to groups', () => {
  test('First tab in a repo', () => {
    const { rail, tabs } = opened(claude(DECK));
    expect(rail.groups).toEqual([
      {
        id: tabs[0].group,
        name: 'agent-deck',
        color: null,
        collapsed: false,
        repo: DECK,
        defaultAgent: 'claude',
        defaultModel: null,
        defaultEffort: null,
      },
    ]);
    expect(rail.activeTab).toBe(tabs[0].id);
  });

  test('the next tab of the repo joins that group, however its path is written', () => {
    const { rail, tabs } = opened(
      claude(FPS),
      claude(DECK),
      codex(`${FPS.toUpperCase().replace(/\\/g, '/')}/`),
    );
    expect(names(rail)).toEqual(['js-fps', 'agent-deck']);
    expect(tabs[2].group).toBe(tabs[0].group);
    expect(order(rail)).toEqual([tabs[0].id, tabs[2].id, tabs[1].id]);
  });

  test('a new tab expands its group', () => {
    const { rail, tabs, newId } = opened(claude(FPS));
    const collapsed = setCollapsed(rail, tabs[0].group, true);
    expect(addTab(collapsed, codex(FPS), newId).rail.groups[0].collapsed).toBe(false);
  });

  test('New tab opened for a chosen group', () => {
    const { rail, newId } = opened(claude(FPS));
    const scratch = createGroup(rail, 'Scratch', newId);
    const collapsed = setCollapsed(scratch.rail, scratch.group.id, true);
    const added = addTab(collapsed, { ...claude(DECK), group: scratch.group.id }, newId);
    expect(added.tab.group).toBe(scratch.group.id);
    expect(names(added.rail)).toEqual(['js-fps', 'Scratch']);
    expect(added.rail.groups[1]).toMatchObject({ collapsed: false, repo: null });
    expect(added.rail.activeTab).toBe(added.tab.id);
  });

  test('an unknown target group falls back to repo-based grouping', () => {
    const { rail, newId } = opened(claude(FPS));
    const added = addTab(rail, { ...claude(DECK), group: 'missing-group' }, newId);
    expect(names(added.rail)).toEqual(['js-fps', 'agent-deck']);
    expect(added.tab.group).toBe(added.rail.groups[1].id);
  });

  test('a saved tab whose group is missing gets one for its repo', () => {
    const { rail } = opened(claude(FPS));
    const loaded = railFromState({ ...rail, groups: [] }, ids());
    expect(names(loaded)).toEqual(['js-fps']);
    expect(loaded.tabs[0].group).toBe(loaded.groups[0].id);
  });
});

describe('Groups can be edited', () => {
  test('Rename and colour', () => {
    const { rail, tabs, newId } = opened(claude(FPS));
    const group = tabs[0].group;
    const edited = setGroupColor(renameGroup(rail, group, 'Thalassa'), group, 'teal');
    expect(edited.groups[0]).toMatchObject({ name: 'Thalassa', color: 'teal', repo: FPS });

    const added = addTab(edited, codex(FPS), newId);
    expect(added.tab.group).toBe(group);
    expect(added.rail.groups).toHaveLength(1);
  });

  test('Delete a group with tabs', () => {
    const { rail, tabs } = opened(claude(FPS), codex(FPS), claude(DECK));
    const visible = setActive(rail, tabs[0].id);
    const { rail: after, closed } = deleteGroup(visible, tabs[0].group);
    expect(closed).toEqual([tabs[0].id, tabs[1].id]);
    expect(names(after)).toEqual(['agent-deck']);
    expect(order(after)).toEqual([tabs[2].id]);
    expect(after.activeTab).toBe(tabs[2].id);
  });

  test('an empty group can be created and deleted', () => {
    const { rail, newId } = opened(claude(FPS));
    const created = createGroup(rail, 'Review', newId);
    expect(created.group).toMatchObject({ name: 'Review', repo: null, collapsed: false });
    expect(names(created.rail)).toEqual(['js-fps', 'Review']);
    const deleted = deleteGroup(created.rail, created.group.id);
    expect(deleted.closed).toEqual([]);
    expect(deleted.rail).toEqual(rail);
  });

  test('collapse and expand', () => {
    const { rail, tabs } = opened(claude(FPS));
    const collapsed = setCollapsed(rail, tabs[0].group, true);
    expect(collapsed.groups[0].collapsed).toBe(true);
    expect(setCollapsed(collapsed, tabs[0].group, false)).toEqual(rail);
  });

  test('an empty name changes nothing', () => {
    const { rail, tabs } = opened(claude(FPS));
    expect(renameGroup(rail, tabs[0].group, '  ')).toBe(rail);
  });

  test('Assign, change, and clear a group folder', () => {
    const { rail, newId } = opened(claude(FPS));
    const created = createGroup(rail, 'Backend', newId);
    const assigned = setGroupRepo(created.rail, created.group.id, DECK);
    expect(assigned.groups[1].repo).toBe(DECK);

    // Reloading preserves the assigned folder.
    const reloaded = railFromState(JSON.parse(JSON.stringify(assigned)), ids());
    expect(reloaded.groups[1].repo).toBe(DECK);

    // Changing the folder updates it without closing tabs; setting the same folder is a no-op.
    const changed = setGroupRepo(assigned, created.group.id, ROOT);
    expect(changed.groups[1].repo).toBe(ROOT);
    expect(setGroupRepo(changed, created.group.id, ROOT)).toBe(changed);

    // Clearing the folder sets it back to null.
    const cleared = setGroupRepo(changed, created.group.id, null);
    expect(cleared.groups[1].repo).toBeNull();
    expect(setGroupRepo(cleared, created.group.id, '   ')).toBe(cleared);
  });
});

describe('Tabs and groups can be reordered', () => {
  test('Move a tab to another group', () => {
    const { rail, tabs, newId } = opened(claude(FPS), codex(FPS));
    const review = createGroup(rail, 'Thalassa review', newId);
    const first = moveTab(review.rail, tabs[0].id, review.group.id, null);
    const moved = moveTab(first, tabs[1].id, review.group.id, tabs[0].id);
    expect(tabsIn(moved, review.group.id).map((tab) => tab.id)).toEqual([tabs[1].id, tabs[0].id]);
    expect(tabsIn(moved, tabs[0].group)).toEqual([]);
    // The tab is the same session: only its group changed.
    expect(moved.tabs.find((tab) => tab.id === tabs[1].id)).toEqual({
      ...tabs[1],
      group: review.group.id,
    });
  });

  test('a tab moves within its group', () => {
    const { rail, tabs } = opened(claude(FPS), codex(FPS), claude(FPS));
    const [a, b, c] = tabs.map((tab) => tab.id);
    const group = tabs[0].group;
    expect(order(moveTab(rail, c, group, a))).toEqual([c, a, b]);
    expect(order(moveTab(rail, a, group, c))).toEqual([b, a, c]);
    expect(order(moveTab(rail, a, group, null))).toEqual([b, c, a]);
  });

  test('a move that changes nothing returns the same rail', () => {
    const { rail, tabs } = opened(claude(FPS), codex(FPS), claude(DECK));
    const [a, b] = tabs.map((tab) => tab.id);
    expect(moveTab(rail, a, tabs[0].group, a)).toBe(rail);
    expect(moveTab(rail, a, tabs[0].group, b)).toBe(rail);
    expect(moveTab(rail, b, tabs[0].group, null)).toBe(rail);
    expect(moveTab(rail, a, 'no such group', null)).toBe(rail);
    expect(moveGroup(rail, tabs[0].group, tabs[2].group)).toBe(rail);
    expect(moveGroup(rail, tabs[2].group, null)).toBe(rail);
  });

  test('groups reorder', () => {
    const { rail, tabs } = opened(claude(FPS), claude(DECK), claude(ROOT));
    const [fps, deck, root] = tabs.map((tab) => tab.group);
    const ids = (next: Rail) => next.groups.map((group) => group.id);
    expect(ids(moveGroup(rail, root, fps))).toEqual([root, fps, deck]);
    expect(ids(moveGroup(rail, fps, null))).toEqual([deck, root, fps]);
    expect(order(moveGroup(rail, root, fps))).toEqual([tabs[2].id, tabs[0].id, tabs[1].id]);
  });
});

describe('Collapsed groups summarise status', () => {
  function summary(...statuses: StatusKind[]) {
    const { rail, tabs } = opened(...statuses.map(() => claude(FPS)));
    return groupSummary(rail, tabs[0].group, (id) => statuses[tabs.findIndex((t) => t.id === id)]);
  }

  test('Waiting tab inside a collapsed group', () => {
    expect(summary('running', 'waiting', 'failed')).toEqual({ count: 3, status: 'waiting' });
  });

  test('then failed, then finished, then running', () => {
    expect(summary('running', 'finished', 'failed').status).toBe('failed');
    expect(summary('running', 'finished', 'ended').status).toBe('finished');
    expect(summary('starting', 'running', 'ended').status).toBe('running');
    expect(summary('starting', 'ended')).toEqual({ count: 2, status: null });
  });
});

describe('Tabs can be renamed', () => {
  test('Rename a tab', () => {
    const { rail, tabs } = opened(claude(FPS));
    const renamed = renameTab(rail, tabs[0].id, ' VO casting ');
    expect(renamed.tabs[0].title).toBe('VO casting');
    // The same after a save and a load.
    const reloaded = railFromState(JSON.parse(JSON.stringify(renamed)), ids());
    expect(reloaded).toEqual(renamed);
  });

  test('an empty title puts the agent name back', () => {
    const { rail, tabs } = opened(codex(FPS));
    const renamed = renameTab(rail, tabs[0].id, 'VO casting');
    expect(renameTab(renamed, tabs[0].id, '').tabs[0].title).toBe('Codex');
  });

  test('loading keeps only the fields the page owns', () => {
    const { rail } = opened(claude(FPS));
    const saved = {
      ...rail,
      tabs: [{ ...rail.tabs[0], sessionId: 'abc', restore: true, process: null }],
    };
    expect(railFromState(saved, ids())).toEqual(rail);
  });
});

describe('Keyboard switching', () => {
  test('Next tab', () => {
    const { rail, tabs } = opened(claude(FPS), claude(DECK), codex(FPS));
    const [a, deck, b] = tabs.map((tab) => tab.id);
    // Rail order, not the order the tabs were opened in.
    expect(order(rail)).toEqual([a, b, deck]);
    const at = (id: string, step: 1 | -1) => tabAt(setActive(rail, id), step);
    expect(at(a, 1)).toBe(b);
    expect(at(b, 1)).toBe(deck);
    expect(at(deck, 1)).toBe(a);
    expect(at(a, -1)).toBe(deck);
  });

  test('there is no next tab in an empty rail', () => {
    expect(tabAt(emptyRail(), 1)).toBeNull();
  });

  test('closing the visible tab shows the next one, or else the one before', () => {
    const { rail, tabs } = opened(claude(FPS), codex(FPS), claude(DECK));
    const [a, b, c] = tabs.map((tab) => tab.id);
    expect(closeTab(setActive(rail, b), b).activeTab).toBe(c);
    expect(closeTab(rail, c).activeTab).toBe(b);
    expect(closeTab(rail, a).activeTab).toBe(c);
    expect(closeTab(closeTab(closeTab(rail, a), b), c).activeTab).toBeNull();
  });
});

describe('Recent project folders', () => {
  test('recordRecentFolder orders most recent first, deduplicates by path, and caps at 20', () => {
    let recent: string[] = [];
    recent = recordRecentFolder(recent, FPS);
    recent = recordRecentFolder(recent, DECK);
    recent = recordRecentFolder(recent, `${FPS.toUpperCase().replace(/\\/g, '/')}/`);
    expect(recent).toEqual([`${FPS.toUpperCase().replace(/\\/g, '/')}/`, DECK]);
    expect(recordRecentFolder(recent, '   ')).toEqual(recent);

    let many: string[] = [];
    for (let i = 1; i <= MAX_RECENT_FOLDERS + 5; i++) {
      many = recordRecentFolder(many, `C:\\repos\\proj-${i}`);
    }
    expect(many).toHaveLength(MAX_RECENT_FOLDERS);
    expect(many[0]).toBe(`C:\\repos\\proj-${MAX_RECENT_FOLDERS + 5}`);
    expect(many.at(-1)).toBe('C:\\repos\\proj-6');
  });

  test('opening tabs and assigning group folders bumps recents; clearing leaves recents intact', () => {
    const { rail, newId } = opened(claude(FPS), claude(DECK));
    expect(rail.recentFolders).toEqual([DECK, FPS]);

    const created = createGroup(rail, 'Backend', newId);
    const assigned = setGroupRepo(created.rail, created.group.id, ROOT);
    expect(assigned.recentFolders).toEqual([ROOT, DECK, FPS]);

    const cleared = setGroupRepo(assigned, created.group.id, null);
    expect(cleared.recentFolders).toEqual([ROOT, DECK, FPS]);
  });

  test('railFromState seeds recents from active tab, remaining tabs, and group folders when missing', () => {
    const { rail, newId } = opened(claude(FPS), claude(DECK));
    const extra = createGroup(rail, 'Custom', newId);
    const withGroupRepo = setGroupRepo(extra.rail, extra.group.id, 'D:\\custom\\api');
    const legacy = {
      groups: withGroupRepo.groups,
      tabs: withGroupRepo.tabs,
      activeTab: withGroupRepo.tabs[0].id,
    };
    const loaded = railFromState(legacy, ids());
    expect(loaded.recentFolders).toEqual([FPS, DECK, 'D:\\custom\\api']);

    const explicit = railFromState({ ...legacy, recentFolders: ['D:\\only', 'D:\\only\\'] }, ids());
    expect(explicit.recentFolders).toEqual(['D:\\only']);
  });
});

describe('Sleeping tabs and group defaults', () => {
  test('setTabSleeping and setGroupSleeping toggle sleeping state cleanly', () => {
    const { rail, tabs } = opened(claude(FPS), codex(FPS), claude(DECK));
    const slept = setTabSleeping(rail, tabs[0].id, true);
    expect(slept.tabs[0].sleeping).toBe(true);
    expect(setTabSleeping(slept, tabs[0].id, true)).toBe(slept);

    const groupSlept = setGroupSleeping(slept, tabs[0].group, true);
    expect(groupSlept.tabs[0].sleeping).toBe(true);
    expect(groupSlept.tabs[1].sleeping).toBe(true);
    expect(groupSlept.tabs[2].sleeping).toBe(false);
    expect(setGroupSleeping(groupSlept, tabs[0].group, true)).toBe(groupSlept);

    const woken = setTabSleeping(groupSlept, tabs[0].id, false);
    expect(woken.tabs[0].sleeping).toBe(false);
  });

  test('opening an agent tab records group defaults while shell tabs leave them alone', () => {
    const { rail, tabs, newId } = opened({
      agent: 'claude',
      folder: FPS,
      model: 'sonnet',
      effort: 'high',
    });
    expect(rail.groups[0]).toMatchObject({
      defaultAgent: 'claude',
      defaultModel: 'sonnet',
      defaultEffort: 'high',
    });

    const withShell = addTab(
      rail,
      { agent: 'shell', folder: FPS, group: tabs[0].group, command: 'npm run dev' },
      newId,
    ).rail;
    expect(withShell.groups[0]).toMatchObject({
      defaultAgent: 'claude',
      defaultModel: 'sonnet',
      defaultEffort: 'high',
    });
  });

  test('setTabPinned moves pinned tab to top of group and nextUrgentTab prioritizes waiting > failed > marked finished', () => {
    const { rail, tabs } = opened(claude(FPS), codex(FPS), claude(DECK));
    const [a, b, c] = tabs.map((tab) => tab.id);
    const pinned = setTabPinned(rail, b, true);
    expect(pinned.tabs.find((t) => t.id === b)?.pinned).toBe(true);
    expect(order(pinned)).toEqual([b, a, c]);

    const active = setActive(pinned, b);
    const statuses: Record<string, StatusKind> = { [b]: 'running', [a]: 'failed', [c]: 'waiting' };
    expect(nextUrgentTab(active, (id) => statuses[id], () => false)).toBe(c);
    statuses[c] = 'finished';
    expect(nextUrgentTab(active, (id) => statuses[id], (id) => id === c)).toBe(a);
    statuses[a] = 'running';
    expect(nextUrgentTab(active, (id) => statuses[id], (id) => id === c)).toBe(c);
  });
});
