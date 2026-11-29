// Every call the page makes to the backend, and every event it hears
// (design.md, "Between the page and the backend").

import { Channel, invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import type {
  Advice,
  Agent,
  AgentOptions,
  AgentView,
  Conversation,
  LoadedApp,
  ProjectAction,
  Rail,
  Repo,
  Settings,
  Size,
  StatusUpdate,
  Tab,
  TabTelemetry,
  TerminalEvent,
} from './types.ts';

export const appLoad = () => invoke<LoadedApp>('app_load');

export const saveState = (state: Rail) => invoke<void>('state_save', { state });

export const saveSettings = (settings: Settings) =>
  invoke<Settings>('settings_save', { settings });

/** Which conversation a session starts with. */
export interface Conversing {
  /** A new one, whatever is saved for the tab. */
  fresh: boolean;
  /** This one, picked for a tab that has none saved yet. */
  resume: string | null;
}

/** Starts the tab's session, ending what ran there before. */
export function startSession(
  tab: Tab,
  { fresh, resume }: Conversing,
  size: Size,
  onOutput: (bytes: Uint8Array) => void,
  onEvent: (event: TerminalEvent) => void,
): Promise<void> {
  // Tauri delivers raw bytes as an `ArrayBuffer`.
  const output = new Channel<ArrayBuffer>();
  output.onmessage = (bytes) => onOutput(new Uint8Array(bytes));
  const events = new Channel<TerminalEvent>();
  events.onmessage = onEvent;
  return invoke('session_start', { tab, fresh, resume, size, output, events });
}

export const writeTerminal = (tab: string, data: string) =>
  invoke<void>('terminal_write', { tab, data });

export const resizeTerminal = (tab: string, size: Size) =>
  invoke<void>('terminal_resize', { tab, size });

/** Ends the tab's program, for a tab being closed. */
export const stopTerminal = (tab: string) => invoke<void>('terminal_stop', { tab });

/** The window now shows `tab`. */
export const tabOpened = (tab: string | null) => invoke<void>('tab_opened', { tab });

export const usageState = () => invoke<AgentView[]>('usage_state');

export const agentOptions = () => invoke<AgentOptions[]>('agent_options');

/** The picker opened, so limits that are getting old are fetched again. */
export const usagePickerOpened = () => invoke<void>('usage_picker_opened');

/** The warning and suggestions for starting `agent` with `model`. */
export const usageAdvice = (agent: Agent, model: string | null) =>
  invoke<Advice>('usage_advice', { agent, model });

export const listRepos = () => invoke<Repo[]>('list_repos');

export const gitBranches = (folders: string[]) =>
  invoke<Record<string, string>>('git_branches', { folders });

export const projectActions = (folder: string) =>
  invoke<ProjectAction[]>('project_actions', { folder });

export const openFolder = (folder: string) => invoke<void>('open_folder', { folder });

export const lastConversation = (agent: Agent, folder: string) =>
  invoke<Conversation | null>('last_conversation', { agent, folder });

/** Asks for a folder with the system's dialog; null if none was chosen. */
export const browseFolder = (from: string) =>
  open({ directory: true, defaultPath: from || undefined, title: 'Choose a folder' });

export const tabTelemetry = (tab: string) =>
  invoke<TabTelemetry | null>('tab_telemetry', { tab });

export const onTabStatus = (hear: (update: StatusUpdate) => void): Promise<UnlistenFn> =>
  listen<StatusUpdate>('tab-status', (event) => hear(event.payload));

export const onTabTelemetry = (hear: (telemetry: TabTelemetry) => void): Promise<UnlistenFn> =>
  listen<TabTelemetry>('tab-telemetry', (event) => hear(event.payload));

/** Files were dropped on a tab's terminal; these are their paths. */
export interface FilesDropped {
  tab: string;
  paths: string[];
}

export const onFilesDropped = (hear: (dropped: FilesDropped) => void): Promise<UnlistenFn> =>
  listen<FilesDropped>('files-dropped', (event) => hear(event.payload));

export const onUsageChanged =(hear: (usage: AgentView[]) => void): Promise<UnlistenFn> =>
  listen<AgentView[]>('usage-changed', (event) => hear(event.payload));
