// The app with a stand-in backend, for Playwright (design.md, "Testing without
// visible windows"). A test says what the backend holds through
// `window.scenario` before the page loads, then drives and inspects the page
// through `window.backend`. Served by the Vite dev server only: no build
// includes it.

import { emit } from '@tauri-apps/api/event';
import { mockIPC } from '@tauri-apps/api/mocks';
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
  Size,
  StatusUpdate,
  Tab,
  TabTelemetry,
  TerminalEvent,
} from '../src/lib/types.ts';

export interface Scenario {
  app: LoadedApp;
  usage?: AgentView[];
  options?: AgentOptions[];
  repos?: Repo[];
  /** Git branches by folder path. */
  branches?: Record<string, string>;
  /** Initial telemetry by tab id. */
  telemetry?: Record<string, TabTelemetry>;
  /** The project actions by folder, or why they cannot be read. */
  actions?: Record<string, ProjectAction[] | string>;
  /** The conversation to resume, by `<agent> <folder>`. */
  conversations?: Record<string, Conversation>;
  /** The advice by `<agent> <model>`, or by agent for any model. */
  advice?: Record<string, Advice>;
  /** The folder the user picks when browsing; without it they cancel. */
  browse?: string;
  /** Commands that answer only once the test releases them. */
  held?: string[];
  /** Commands that fail, with their error. */
  failing?: Record<string, string>;
  /**
   * Tabs whose programs print nothing as they start. Every other program
   * prints nothing visible at once, so restore need not wait for it.
   */
  quiet?: string[];
}

export interface Call {
  command: string;
  args: Record<string, unknown>;
}

interface Session {
  tab: Tab;
  fresh: boolean;
  resume: string | null;
  size: Size;
  output: { onmessage(bytes: ArrayBuffer): void };
  events: { onmessage(event: TerminalEvent): void };
}

export interface MockBackend {
  /** Every command the page sent, in order. */
  calls: Call[];
  /**
   * Prints in a tab, as the program of its latest session would, or that of its
   * session number `nth`, counting from 0.
   */
  print(tab: string, text: string, nth?: number): void;
  /** Sends on a session's events channel, chosen as for `print`. */
  tell(tab: string, event: TerminalEvent, nth?: number): void;
  status(update: Pick<StatusUpdate, 'tab' | 'status'> & Partial<StatusUpdate>): Promise<void>;
  telemetry(update: TabTelemetry): Promise<void>;
  usage(usage: AgentView[]): Promise<void>;
  /** Reports files dropped on a tab, as the backend does once it has their paths. */
  filesDropped(tab: string, paths: string[]): Promise<void>;
  /** Lets a held command's calls answer. */
  release(command: string): void;
}

declare global {
  interface Window {
    scenario?: Scenario;
    backend: MockBackend;
  }
}

const scenario: Scenario = window.scenario ?? {
  app: {
    state: { groups: [], tabs: [], activeTab: null, recentFolders: [] } satisfies Rail,
    starts: [],
    settings: { scrollback: 5_000, lowQuota: 90 },
  },
};

const sessions = new Map<string, Session[]>();

function session(tab: string, nth = -1): Session {
  const found = sessions.get(tab)?.at(nth);
  if (!found) throw new Error(`no session ${nth} was started for ${tab}`);
  return found;
}

const held = new Map(
  (scenario.held ?? []).map((command) => {
    let open = () => {};
    const opened = new Promise<void>((resolve) => (open = resolve));
    return [command, { open, opened }];
  }),
);

/** What the backend would reply to a command. */
function reply(command: string, args: Record<string, unknown>): unknown {
  const { agent, model, folder } = args as { agent: Agent; model: string | null; folder: string };
  switch (command) {
    case 'list_repos':
      return scenario.repos ?? [];
    case 'git_branches':
      return scenario.branches ?? {};
    case 'project_actions': {
      const actions = scenario.actions?.[folder] ?? [];
      if (typeof actions === 'string') throw actions;
      return actions;
    }
    case 'last_conversation':
      return scenario.conversations?.[`${agent} ${folder}`] ?? null;
    case 'usage_advice':
      return (
        scenario.advice?.[`${agent} ${model}`] ??
        scenario.advice?.[agent] ?? { low: [], alternative: null, best: null }
      );
    case 'plugin:dialog|open':
      return scenario.browse ?? null;
    case 'usage_state':
      return scenario.usage ?? [];
    case 'agent_options':
      return scenario.options ?? [];
    case 'app_load':
      return scenario.app;
    case 'settings_save':
      return args.settings;
    case 'tab_telemetry':
      return scenario.telemetry?.[args.tab as string] ?? null;
    case 'state_save':
    case 'terminal_write':
    case 'terminal_resize':
    case 'terminal_stop':
    case 'tab_opened':
    case 'open_folder':
    case 'usage_picker_opened':
      return null;
    default:
      throw new Error(`the page sent an unknown command: ${command}`);
  }
}

window.backend = {
  calls: [],
  print: (tab, text, nth) =>
    session(tab, nth).output.onmessage(new TextEncoder().encode(text).buffer),
  tell: (tab, event, nth) => session(tab, nth).events.onmessage(event),
  status: (update) => emit('tab-status', { marked: false, sessionId: null, ...update }),
  telemetry: (update) => emit('tab-telemetry', update),
  usage: (usage) => emit('usage-changed', usage),
  filesDropped: (tab, paths) => emit('files-dropped', { tab, paths }),
  release: (command) => held.get(command)?.open(),
};

mockIPC(
  (command, payload) => {
    const args = (payload ?? {}) as Record<string, unknown>;
    // Channels are kept as they are; the rest as the backend would receive it.
    const { output, events, ...plain } = args;
    window.backend.calls.push({ command, args: JSON.parse(JSON.stringify(plain)) });
    const failure = scenario.failing?.[command];
    if (failure !== undefined) throw failure;
    if (command === 'session_start') {
      const started = { ...plain, output, events } as unknown as Session;
      sessions.set(started.tab.id, [...(sessions.get(started.tab.id) ?? []), started]);
      if (!scenario.quiet?.includes(started.tab.id)) {
        // After the reply, as a real program's first output comes.
        setTimeout(() => started.output.onmessage(new ArrayBuffer(0)));
      }
      return null;
    }
    const wait = held.get(command);
    return wait ? wait.opened.then(() => reply(command, args)) : reply(command, args);
  },
  { shouldMockEvents: true },
);

// After the mock is in place, as the real backend is before the page loads.
await import('../src/main.ts');
