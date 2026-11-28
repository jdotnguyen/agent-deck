// What the page and the backend exchange. These mirror the Rust types, which
// serialise in camelCase (design.md, "Between the page and the backend").

export type Agent = 'claude' | 'codex' | 'antigravity' | 'shell';

export interface Group {
  id: string;
  name: string;
  /** A name from the rail's palette, or none. */
  color: string | null;
  collapsed: boolean;
  /** The repo whose new tabs join this group; null for a group created empty. */
  repo: string | null;
  /** Preferred agent, model, and effort remembered for new tabs in this group. */
  defaultAgent?: Agent | null;
  defaultModel?: string | null;
  defaultEffort?: string | null;
}

export interface Tab {
  id: string;
  /** Id of the group the tab is in. */
  group: string;
  agent: Agent;
  folder: string;
  title: string;
  /** Null leaves the choice to the CLI. */
  model: string | null;
  effort: string | null;
  /** The command line of a shell tab's project action. */
  command: string | null;
  /** True when put to sleep (CLI stopped, kept in rail to resume on click). */
  sleeping?: boolean;
  /** True when pinned at the top of its group and exempt from Sleep inactive. */
  pinned?: boolean;
}

/** The groups and tabs, in rail order: groups, then each group's tabs. */
export interface Rail {
  groups: Group[];
  tabs: Tab[];
  /** The tab the window shows. */
  activeTab: string | null;
  /** Recently opened project folders, most recent first. */
  recentFolders: string[];
}

export type Status =
  | { kind: 'starting' | 'running' | 'waiting' | 'finished' | 'ended' | 'sleeping' }
  | { kind: 'failed'; code: number };

export type StatusKind = Status['kind'];

/** A `tab-status` event. */
export interface StatusUpdate {
  tab: string;
  status: Status;
  marked: boolean;
  sessionId: string | null;
}

export interface Size {
  cols: number;
  rows: number;
}

/** What a session's `events` channel carries. */
export type TerminalEvent =
  | { kind: 'exited'; code: number; class: 'stoppedByApp' | 'endedByUser' | 'failed' }
  /** The agent says the saved conversation does not exist. */
  | { kind: 'resumeFailed' };

export interface Snippet {
  label: string;
  command: string;
}

export interface Settings {
  /** Scrollback lines kept per tab. */
  scrollback: number;
  /** Terminal font size in pixels. */
  fontSize?: number;
  /** Use, in percent, from which a limit counts as nearly used up. */
  lowQuota: number;
  /** Context fill, in percent, from which the HUD recommends clearing. */
  clearAt?: number;
  /** Quick-command snippets shown in the session HUD. */
  snippets?: Snippet[];
}

/** Live model, effort, and context-window usage for a tab. */
export interface TabTelemetry {
  tab: string;
  model: string | null;
  effort: string | null;
  contextUsed: number | null;
  contextWindow: number | null;
}

/** The reply to `app_load`. */
export interface LoadedApp {
  state: Rail;
  /** The tabs whose sessions to start, in this order. */
  starts: string[];
  settings: Settings;
}

export interface Limit {
  /** The model pool (Antigravity), or empty. */
  group: string;
  label: string;
  /** Percent used. */
  used: number;
  /** Seconds since 1970; 0 if unknown. */
  reset: number;
  /** Length of the window: 300 is five hours, 10080 a week. */
  minutes: number;
  /** The CLI's own words about the reset when they could not be read. */
  note: string;
}

export interface AgentUsage {
  /** Seconds since 1970. */
  fetched: number;
  limits: Limit[];
  extra: string[];
}

export interface AgentView {
  agent: Agent;
  installed: boolean;
  fetching: boolean;
  error: string | null;
  usage: AgentUsage | null;
}

/** A folder the picker lists. */
export interface Repo {
  name: string;
  path: string;
  /** The root folder itself. */
  root: boolean;
}

/** A command saved for a repo, run in a shell tab. */
export interface ProjectAction {
  name: string;
  run: string;
}

/** The conversation the picker offers to resume. */
export interface Conversation {
  id: string;
  /** Seconds since 1970; 0 if unknown. */
  lastUsed: number;
}

/** What the picker says about starting an agent. */
export interface Advice {
  /** The nearly used-up limits the choice would draw on. */
  low: Limit[];
  /** An installed agent that is not low, when this one is. */
  alternative: Agent | null;
  /** The installed agent with the most room. */
  best: Agent | null;
}

export interface AgentOptions {
  agent: Agent;
  installed: boolean;
  models: {
    defaultModel: string | null;
    defaultEffort?: string | null;
    defaultEfforts: string[];
    models: { id: string; name: string; efforts: string[] }[];
  };
}
