// The rail model: groups and tabs, their order and their editing, as pure
// functions. Each returns a new rail and leaves the given one alone; one that
// changes nothing returns the rail it was given.

import type { Agent, Group, Rail, StatusKind, Tab } from './types.ts';

export const AGENT_NAMES: Record<Agent, string> = {
  claude: 'Claude Code',
  codex: 'Codex',
  antigravity: 'Antigravity',
  shell: 'Shell',
};

export const GROUP_COLORS = [
  'grey',
  'blue',
  'teal',
  'green',
  'yellow',
  'orange',
  'red',
  'pink',
  'purple',
] as const;

export type GroupColor = (typeof GROUP_COLORS)[number];

export const MAX_RECENT_FOLDERS = 20;

export function emptyRail(): Rail {
  return { groups: [], tabs: [], activeTab: null, recentFolders: [] };
}

/** Moves `folder` to the front of `recent`, deduplicating by path and capping at {@link MAX_RECENT_FOLDERS}. */
export function recordRecentFolder(recent: readonly string[], folder: string): string[] {
  const trimmed = folder.trim();
  if (!trimmed) return [...recent];
  const key = folderKey(trimmed);
  return [trimmed, ...recent.filter((candidate) => folderKey(candidate) !== key)].slice(
    0,
    MAX_RECENT_FOLDERS,
  );
}

/** The last part of a folder's path, as the rail shows a repo. */
export function repoName(folder: string): string {
  const parts = folder.split(/[\\/]+/).filter(Boolean);
  return parts.at(-1) ?? folder;
}

/** How two folders are compared: without case, with `\`, without a trailing one. */
export function folderKey(folder: string): string {
  return folder.replace(/\//g, '\\').replace(/\\+$/, '').toLowerCase();
}

/**
 * The folder a new tab's picker starts at: the repo of the group it was opened
 * from, which without one given is the visible tab's. Null when neither says.
 */
export function startFolder(rail: Rail, from: string | null): string | null {
  const active = rail.tabs.find((tab) => tab.id === rail.activeTab);
  const group = rail.groups.find((candidate) => candidate.id === (from ?? active?.group));
  return group?.repo ?? active?.folder ?? null;
}

export function tabsIn(rail: Rail, group: string): Tab[] {
  return rail.tabs.filter((tab) => tab.group === group);
}

/** The tabs as the rail shows them, top to bottom. */
export function railOrder(rail: Rail): Tab[] {
  return rail.groups.flatMap((group) => tabsIn(rail, group.id));
}

/**
 * A saved state as a rail. Only the fields the page owns are kept; a tab whose
 * group is missing gets a group for its repo rather than being lost.
 */
export function railFromState(
  state: Omit<Rail, 'recentFolders'> & { recentFolders?: string[] },
  newId: () => string,
): Rail {
  const groups = state.groups.map(
    ({ id, name, color, collapsed, repo, defaultAgent, defaultModel, defaultEffort }) => ({
      id,
      name,
      color: color ?? null,
      collapsed: collapsed ?? false,
      repo: repo ?? null,
      defaultAgent: defaultAgent ?? null,
      defaultModel: defaultModel ?? null,
      defaultEffort: defaultEffort ?? null,
    }),
  );
  const tabs = state.tabs.map((tab): Tab => {
    let group = tab.group;
    if (!groups.some((candidate) => candidate.id === group)) {
      group = groupForRepo(groups, tab.folder, newId);
    }
    return {
      id: tab.id,
      group,
      agent: tab.agent,
      folder: tab.folder,
      title: tab.title,
      model: tab.model ?? null,
      effort: tab.effort ?? null,
      command: tab.command ?? null,
      sleeping: tab.sleeping ?? false,
      pinned: tab.pinned ?? false,
    };
  });
  const rail: Rail = { groups, tabs, activeTab: state.activeTab ?? null, recentFolders: [] };
  if (!tabs.some((tab) => tab.id === rail.activeTab)) {
    rail.activeTab = railOrder(rail)[0]?.id ?? null;
  }
  const seen = new Set<string>();
  const pushRecent = (folder: string | null | undefined) => {
    const trimmed = folder?.trim();
    if (!trimmed || rail.recentFolders.length >= MAX_RECENT_FOLDERS) return;
    const key = folderKey(trimmed);
    if (seen.has(key)) return;
    seen.add(key);
    rail.recentFolders.push(trimmed);
  };
  if (state.recentFolders && state.recentFolders.length > 0) {
    for (const folder of state.recentFolders) pushRecent(folder);
  } else {
    const active = tabs.find((tab) => tab.id === rail.activeTab);
    pushRecent(active?.folder);
    for (const tab of railOrder(rail)) pushRecent(tab.folder);
    for (const group of groups) pushRecent(group.repo);
  }
  return rail;
}

/** The id of the repo's group, appending a new group to `groups` if none. */
function groupForRepo(groups: Group[], folder: string, newId: () => string): string {
  const key = folderKey(folder);
  const found = groups.find((group) => group.repo !== null && folderKey(group.repo) === key);
  if (found) return found.id;
  const group: Group = {
    id: newId(),
    name: repoName(folder),
    color: null,
    collapsed: false,
    repo: folder,
    defaultAgent: null,
    defaultModel: null,
    defaultEffort: null,
  };
  groups.push(group);
  return group.id;
}

export interface NewTab {
  agent: Agent;
  folder: string;
  group?: string | null;
  title?: string;
  model?: string | null;
  effort?: string | null;
  command?: string | null;
}

/**
 * Opens a tab at the end of its chosen group (or its repo's group, creating it
 * if there is none), expands that group and makes the tab the visible one.
 */
export function addTab(rail: Rail, spec: NewTab, newId: () => string): { rail: Rail; tab: Tab } {
  const groups = [...rail.groups];
  const group =
    spec.group && groups.some((candidate) => candidate.id === spec.group)
      ? spec.group
      : groupForRepo(groups, spec.folder, newId);
  const tab: Tab = {
    id: newId(),
    group,
    agent: spec.agent,
    folder: spec.folder,
    title: spec.title?.trim() || AGENT_NAMES[spec.agent],
    model: spec.model ?? null,
    effort: spec.effort ?? null,
    command: spec.command ?? null,
    sleeping: false,
    pinned: false,
  };
  const updatedGroups =
    spec.agent === 'shell'
      ? groups
      : groups.map((candidate) =>
          candidate.id === group
            ? {
                ...candidate,
                defaultAgent: spec.agent,
                defaultModel: spec.model ?? null,
                defaultEffort: spec.effort ?? null,
              }
            : candidate,
        );
  const next: Rail = {
    groups: updatedGroups,
    tabs: [...rail.tabs, tab],
    activeTab: tab.id,
    recentFolders: recordRecentFolder(rail.recentFolders, spec.folder),
  };
  return { rail: setCollapsed(next, group, false), tab };
}

/** Adds an empty group at the bottom of the rail. */
export function createGroup(
  rail: Rail,
  name: string,
  newId: () => string,
): { rail: Rail; group: Group } {
  const group: Group = {
    id: newId(),
    name,
    color: null,
    collapsed: false,
    repo: null,
    defaultAgent: null,
    defaultModel: null,
    defaultEffort: null,
  };
  return { rail: { ...rail, groups: [...rail.groups, group] }, group };
}

function editGroup(rail: Rail, id: string, change: Partial<Group>): Rail {
  const group = rail.groups.find((candidate) => candidate.id === id);
  const keys = Object.keys(change) as (keyof Group)[];
  if (!group || keys.every((key) => group[key] === change[key])) return rail;
  return {
    ...rail,
    groups: rail.groups.map((candidate) =>
      candidate === group ? { ...group, ...change } : candidate,
    ),
  };
}

/** An empty name changes nothing. The group keeps its repo. */
export function renameGroup(rail: Rail, id: string, name: string): Rail {
  const trimmed = name.trim();
  return trimmed ? editGroup(rail, id, { name: trimmed }) : rail;
}

export function setGroupColor(rail: Rail, id: string, color: GroupColor | null): Rail {
  return editGroup(rail, id, { color });
}

export function setGroupRepo(rail: Rail, id: string, repo: string | null): Rail {
  const trimmed = repo?.trim() || null;
  const edited = editGroup(rail, id, { repo: trimmed });
  if (edited === rail || trimmed === null) return edited;
  return { ...edited, recentFolders: recordRecentFolder(edited.recentFolders, trimmed) };
}

export function setCollapsed(rail: Rail, id: string, collapsed: boolean): Rail {
  return editGroup(rail, id, { collapsed });
}

/** An empty title puts the agent's name back. */
export function renameTab(rail: Rail, id: string, title: string): Rail {
  const tab = rail.tabs.find((candidate) => candidate.id === id);
  if (!tab) return rail;
  const next = title.trim() || AGENT_NAMES[tab.agent];
  if (next === tab.title) return rail;
  return {
    ...rail,
    tabs: rail.tabs.map((candidate) => (candidate === tab ? { ...tab, title: next } : candidate)),
  };
}

export function setActive(rail: Rail, id: string): Rail {
  if (id === rail.activeTab || !rail.tabs.some((tab) => tab.id === id)) return rail;
  return { ...rail, activeTab: id };
}

export function setTabSleeping(rail: Rail, id: string, sleeping: boolean): Rail {
  const tab = rail.tabs.find((candidate) => candidate.id === id);
  if (!tab || Boolean(tab.sleeping) === sleeping) return rail;
  return {
    ...rail,
    tabs: rail.tabs.map((candidate) => (candidate === tab ? { ...tab, sleeping } : candidate)),
  };
}

export function setGroupSleeping(rail: Rail, groupId: string, sleeping: boolean): Rail {
  let changed = false;
  const tabs = rail.tabs.map((tab) => {
    if (tab.group !== groupId || Boolean(tab.sleeping) === sleeping) return tab;
    changed = true;
    return { ...tab, sleeping };
  });
  return changed ? { ...rail, tabs } : rail;
}

/** Pins or unpins a tab, moving a newly pinned tab to the top of its group. */
export function setTabPinned(rail: Rail, id: string, pinned: boolean): Rail {
  const tab = rail.tabs.find((candidate) => candidate.id === id);
  if (!tab || Boolean(tab.pinned) === pinned) return rail;
  const updated = { ...tab, pinned };
  const others = rail.tabs.filter((candidate) => candidate !== tab);
  if (pinned) {
    const firstUnpinned = others.find(
      (candidate) => candidate.group === tab.group && !candidate.pinned,
    );
    return { ...rail, tabs: placed(others, updated, firstUnpinned?.id ?? null) };
  }
  const firstUnpinned = others.find(
    (candidate) => candidate.group === tab.group && !candidate.pinned,
  );
  return { ...rail, tabs: placed(others, updated, firstUnpinned?.id ?? null) };
}

/** Next urgent tab in rail order after the active tab: waiting → failed → marked finished. */
export function nextUrgentTab(
  rail: Rail,
  statusOf: (tab: string) => StatusKind,
  markedOf: (tab: string) => boolean,
): string | null {
  const order = railOrder(rail);
  if (order.length === 0) return null;
  const at = order.findIndex((tab) => tab.id === rail.activeTab);
  const rotated = at < 0 ? order : [...order.slice(at + 1), ...order.slice(0, at + 1)];
  const find = (pred: (tab: Tab) => boolean) => rotated.find(pred)?.id ?? null;
  return (
    find((tab) => statusOf(tab.id) === 'waiting') ??
    find((tab) => statusOf(tab.id) === 'failed') ??
    find((tab) => markedOf(tab.id) && statusOf(tab.id) === 'finished')
  );
}

/** The tab `step` places after the visible one in rail order, wrapping round. */
export function tabAt(rail: Rail, step: 1 | -1): string | null {
  const order = railOrder(rail);
  if (order.length === 0) return null;
  const at = order.findIndex((tab) => tab.id === rail.activeTab);
  if (at < 0) return order[step > 0 ? 0 : order.length - 1].id;
  return order[(at + step + order.length) % order.length].id;
}

/**
 * Removes a tab. If it was the visible one, the next tab after it in the rail
 * takes its place, or else the one before it.
 */
export function closeTab(rail: Rail, id: string): Rail {
  if (!rail.tabs.some((tab) => tab.id === id)) return rail;
  let activeTab = rail.activeTab;
  if (activeTab === id) {
    const order = railOrder(rail);
    const at = order.findIndex((tab) => tab.id === id);
    activeTab = (order[at + 1] ?? order[at - 1])?.id ?? null;
  }
  return { ...rail, tabs: rail.tabs.filter((tab) => tab.id !== id), activeTab };
}

/**
 * Removes a group, closing each of its tabs as {@link closeTab} does. `closed`
 * lists those tabs, whose programs the caller ends.
 */
export function deleteGroup(rail: Rail, id: string): { rail: Rail; closed: string[] } {
  if (!rail.groups.some((group) => group.id === id)) return { rail, closed: [] };
  const closed = tabsIn(rail, id).map((tab) => tab.id);
  const emptied = closed.reduce(closeTab, rail);
  return {
    rail: { ...emptied, groups: emptied.groups.filter((group) => group.id !== id) },
    closed,
  };
}

/** `items` with `item` put before the one with id `before`, or at the end. */
function placed<T extends { id: string }>(items: T[], item: T, before: string | null): T[] {
  const at = items.findIndex((candidate) => candidate.id === before);
  return at < 0 ? [...items, item] : [...items.slice(0, at), item, ...items.slice(at)];
}

const sameOrder = (a: { id: string }[], b: { id: string }[]) =>
  a.every((item, index) => item.id === b[index].id);

/**
 * Moves a tab into `group`, before the tab `before`, or to the group's end when
 * that is null or not in the group.
 */
export function moveTab(rail: Rail, id: string, group: string, before: string | null): Rail {
  const tab = rail.tabs.find((candidate) => candidate.id === id);
  if (!tab || before === id || !rail.groups.some((candidate) => candidate.id === group)) {
    return rail;
  }
  const moved = tab.group === group ? tab : { ...tab, group };
  const others = rail.tabs.filter((candidate) => candidate !== tab);
  const target = others.some((candidate) => candidate.id === before && candidate.group === group)
    ? before
    : null;
  // Only the order within a group matters, so the end of the list is the end of
  // every group.
  const tabs = placed(others, moved, target);
  const next = { ...rail, tabs };
  const unchanged = moved === tab && sameOrder(railOrder(rail), railOrder(next));
  return unchanged ? rail : next;
}

/** Moves a group before the group `before`, or to the bottom when null. */
export function moveGroup(rail: Rail, id: string, before: string | null): Rail {
  const group = rail.groups.find((candidate) => candidate.id === id);
  if (!group || before === id) return rail;
  const groups = placed(
    rail.groups.filter((candidate) => candidate !== group),
    group,
    before,
  );
  return sameOrder(rail.groups, groups) ? rail : { ...rail, groups };
}

/** Most urgent first. Starting and ended tabs say nothing about a group. */
const URGENCY: StatusKind[] = ['waiting', 'failed', 'finished', 'running'];

export function mostUrgent(statuses: Iterable<StatusKind>): StatusKind | null {
  const present = new Set(statuses);
  return URGENCY.find((kind) => present.has(kind)) ?? null;
}

/** What a collapsed group's header shows. */
export function groupSummary(
  rail: Rail,
  group: string,
  statusOf: (tab: string) => StatusKind,
): { count: number; status: StatusKind | null } {
  const tabs = tabsIn(rail, group);
  return { count: tabs.length, status: mostUrgent(tabs.map((tab) => statusOf(tab.id))) };
}
