// The app's state, and what the user can do to it. The components read it and
// call it; the rail model decides what each edit does.

import { tick } from 'svelte';
import { loadMuted, playChime, saveMuted } from './alerts.ts';
import * as backend from './backend.ts';
import { dropText } from './dropped.ts';
import { clearCommand } from './hud.ts';
import * as model from './rail.ts';
import { Terminals } from './terminals.ts';
import type {
  Agent,
  AgentView,
  Rail,
  Settings,
  Status,
  StatusUpdate,
  TabTelemetry,
  TerminalEvent,
} from './types.ts';

/** Why a tab's session needs more than "start again". */
export type Problem = { kind: 'resumeFailed' } | { kind: 'startFailed'; message: string };

export interface Session {
  status: Status;
  /** It came to need the user while they were not looking at it. */
  marked: boolean;
  problem: Problem | null;
}

/** A question to answer before something is thrown away. */
export interface Question {
  title: string;
  message: string;
  action: string;
  confirmed(): void;
}

/**
 * A restored session starts once the one before it has printed something, or
 * after this long (design.md, "Restore runs one session at a time").
 */
export const RESTORE_PACE_MS = 1_500;

const NEW_SESSION: Session = { status: { kind: 'starting' }, marked: false, problem: null };
const SLEEPING_SESSION: Session = { status: { kind: 'sleeping' }, marked: false, problem: null };

/** Reports a backend call that failed and leaves the app as it was. */
const ignored = (what: string) => (error: unknown) => console.warn(`${what} failed:`, error);

export class Deck {
  rail = $state.raw<Rail>(model.emptyRail());
  sessions = $state<Record<string, Session>>({});
  telemetry = $state<Record<string, TabTelemetry>>({});
  /** Git branch by normalized folderKey, refreshed only on events. */
  branches = $state.raw<Record<string, string>>({});
  muted = $state(loadMuted());
  settings = $state.raw<Settings>({ scrollback: 5_000, lowQuota: 90, clearAt: 75 });
  usage = $state.raw<AgentView[]>([]);
  /** The model each agent's own settings pick. */
  defaultModels = $state.raw<Partial<Record<Agent, string>>>({});
  /** The effort each agent's own settings pick. */
  defaultEfforts = $state.raw<Partial<Record<Agent, string>>>({});
  question = $state.raw<Question | null>(null);
  /** Set while the new-tab picker is open. */
  picker = $state.raw<{ folder: string | null; group: string | null } | null>(null);
  loadError = $state<string | null>(null);

  readonly terminals = new Terminals({
    // Both fail once the program has ended, which is no news.
    input: (tab, data) => void backend.writeTerminal(tab, data).catch(() => {}),
    resize: (tab, size) => void backend.resizeTerminal(tab, size).catch(() => {}),
  });

  /** False until the saved state is in, so that it is never saved over. */
  private loaded = false;
  /** Each tab's latest start, to drop what an earlier one still says. */
  private starts = new Map<string, number>();
  /**
   * The conversation picked for a new tab, until a session has started with it
   * and the backend knows it.
   */
  private picked = new Map<string, string>();

  /**
   * Loads the saved tabs and starts their sessions. Returns what stops the app
   * listening. The terminal pane must be on the page.
   */
  boot(): () => void {
    let stopped = false;
    const listeners: (() => void)[] = [];
    const listening = (listener: () => void) => {
      if (stopped) listener();
      else listeners.push(listener);
    };

    const usage = async () => {
      let heard = false;
      listening(
        await backend.onUsageChanged((view) => {
          heard = true;
          this.usage = view;
        }),
      );
      const view = await backend.usageState();
      // An event that came in the meantime is newer than the reply.
      if (!heard) this.usage = view;
      const options = await backend.agentOptions();
      this.defaultModels = Object.fromEntries(
        options.map((option) => [option.agent, option.models.defaultModel ?? '']),
      );
      this.defaultEfforts = Object.fromEntries(
        options.map((option) => [option.agent, option.models.defaultEffort ?? '']),
      );
    };

    const tabs = async () => {
      listening(await backend.onTabStatus((update) => this.heardStatus(update)));
      listening(
        await backend.onTabTelemetry((update) => {
          if (this.sessions[update.tab]) this.telemetry[update.tab] = update;
        }),
      );
      listening(
        await backend.onFilesDropped(({ tab, paths }) => this.terminals.paste(tab, dropText(paths))),
      );
      const app = await backend.appLoad();
      if (stopped) return;
      this.settings = app.settings;
      this.terminals.scrollback = app.settings.scrollback;
      this.terminals.fontSize = app.settings.fontSize ?? 14;
      this.rail = model.railFromState(app.state, () => crypto.randomUUID());
      for (const tab of this.rail.tabs) {
        this.sessions[tab.id] ??= tab.sleeping ? { ...SLEEPING_SESSION } : { ...NEW_SESSION };
      }
      this.loaded = true;
      void this.refreshBranches();
      // Let the HUD bar render before measuring the terminal pane for restored sessions.
      await tick();
      if (stopped) return;
      this.showActive();
      // One at a time: each waits for the one before to print something.
      for (const tab of app.starts) {
        if (stopped) return;
        await this.start(tab, false, RESTORE_PACE_MS);
      }
    };

    usage().catch(ignored('reading the usage limits'));
    tabs().catch((error: unknown) => {
      if (!this.loaded) this.loadError = String(error);
      console.warn('loading the saved tabs failed:', error);
    });

    return () => {
      stopped = true;
      for (const listener of listeners) listener();
    };
  }

  status(tab: string): Status {
    const session = this.sessions[tab];
    if (!session) return NEW_SESSION.status;
    // Whatever the program is doing, it has not got its conversation back.
    if (session.problem?.kind === 'resumeFailed') return { kind: 'failed', code: -1 };
    return session.status;
  }

  /** Whether closing the tab would end a program. */
  running(tab: string): boolean {
    const { kind } = this.status(tab);
    return kind !== 'ended' && kind !== 'failed' && kind !== 'sleeping';
  }

  /** Makes an edit to the rail, saves it, and shows the tab it makes visible. */
  edit(next: Rail): void {
    if (next === this.rail) return;
    const shown = this.rail.activeTab;
    const prevRepos = this.rail.groups.map((g) => g.repo ?? '').join('\n');
    const nextRepos = next.groups.map((g) => g.repo ?? '').join('\n');
    this.rail = next;
    if (this.loaded) backend.saveState(next).catch(ignored('saving the tabs'));
    if (nextRepos !== prevRepos) void this.refreshBranches();
    if (next.activeTab !== shown) this.showActive();
  }

  toggleMuted(): void {
    this.muted = !this.muted;
    saveMuted(this.muted);
  }

  /** Persists updated UI settings and applies them live. */
  async updateSettings(next: Settings): Promise<Settings> {
    const saved = await backend.saveSettings(next);
    this.settings = saved;
    this.terminals.setScrollback(saved.scrollback);
    if (saved.fontSize != null) this.terminals.setFontSize(saved.fontSize);
    return saved;
  }

  /** Adjusts terminal font size by `delta` (or resets to 14 when 0) and persists it. */
  zoom(delta: number): void {
    const current = this.settings.fontSize ?? 14;
    const nextSize = delta === 0 ? 14 : Math.max(9, Math.min(28, current + delta));
    if (nextSize === current) return;
    void this.updateSettings({ ...this.settings, fontSize: nextSize }).catch(
      ignored('saving the font size'),
    );
  }

  /** Copies `id`'s terminal buffer to the clipboard. */
  copyOutput(id: string): void {
    const text = this.terminals.readBuffer(id);
    if (text) void navigator.clipboard.writeText(text).catch(() => {});
    this.terminals.focus();
  }

  /** Reads `.git/HEAD` for each foldered group (event-driven, zero polling). */
  async refreshBranches(): Promise<void> {
    const folders = [
      ...new Set(this.rail.groups.map((g) => g.repo).filter((r): r is string => Boolean(r))),
    ];
    if (folders.length === 0) {
      this.branches = {};
      return;
    }
    try {
      const found = await backend.gitBranches(folders);
      this.branches = Object.fromEntries(
        Object.entries(found).map(([path, branch]) => [model.folderKey(path), branch]),
      );
    } catch {
      // Non-fatal: leave existing branch pills alone.
    }
  }

  /** Shows a tab and gives its terminal the keyboard, waking it if sleeping. */
  activate(tab: string): void {
    const target = this.rail.tabs.find((candidate) => candidate.id === tab);
    if (target?.sleeping) {
      this.wakeTab(tab, true);
      return;
    }
    if (tab === this.rail.activeTab) this.terminals.focus();
    else this.edit(model.setActive(this.rail, tab));
  }

  /** Puts a running tab to sleep: stops its CLI and frees xterm while keeping its session. */
  sleepTab(id: string): void {
    const tab = this.rail.tabs.find((candidate) => candidate.id === id);
    if (!tab || tab.sleeping) return;
    this.end(id);
    this.terminals.remove(id);
    this.sessions[id] = { ...SLEEPING_SESSION };
    this.edit(model.setTabSleeping(this.rail, id, true));
  }

  /** Puts every awake tab in `groupId` to sleep. */
  sleepGroup(groupId: string): void {
    const awake = model.tabsIn(this.rail, groupId).filter((tab) => !tab.sleeping);
    if (awake.length === 0) return;
    for (const tab of awake) {
      this.end(tab.id);
      this.terminals.remove(tab.id);
      this.sessions[tab.id] = { ...SLEEPING_SESSION };
    }
    this.edit(model.setGroupSleeping(this.rail, groupId, true));
  }

  /** Puts every awake, unpinned tab except the currently visible one to sleep. */
  sleepInactive(): void {
    const awake = this.rail.tabs.filter(
      (tab) => !tab.sleeping && !tab.pinned && tab.id !== this.rail.activeTab,
    );
    if (awake.length === 0) return;
    let next = this.rail;
    for (const tab of awake) {
      this.end(tab.id);
      this.terminals.remove(tab.id);
      this.sessions[tab.id] = { ...SLEEPING_SESSION };
      next = model.setTabSleeping(next, tab.id, true);
    }
    this.edit(next);
  }

  /** Pins or unpins a tab (pinned tabs stay at the top of their group and skip Sleep inactive). */
  pinTab(id: string, pinned: boolean): void {
    this.edit(model.setTabPinned(this.rail, id, pinned));
  }

  /** Opens a fresh tab in the same group and folder with the same configuration. */
  duplicateTab(id: string): void {
    const tab = this.rail.tabs.find((candidate) => candidate.id === id);
    if (!tab) return;
    this.openTab({
      agent: tab.agent,
      folder: tab.folder,
      group: tab.group,
      title: tab.agent === 'shell' ? tab.title : undefined,
      model: tab.model,
      effort: tab.effort,
      command: tab.command,
    });
  }

  /** Activates the next tab needing attention (waiting → failed → marked finished). */
  jumpUrgent(): void {
    const next = model.nextUrgentTab(
      this.rail,
      (id) => this.status(id).kind,
      (id) => Boolean(this.sessions[id]?.marked),
    );
    if (next !== null) this.activate(next);
  }

  /** Opens a folder in File Explorer. */
  openFolder(folder: string): void {
    backend.openFolder(folder).catch(ignored('opening the folder'));
  }

  /** Wakes a sleeping tab and resumes its saved session. */
  wakeTab(id: string, activate = false): void {
    const tab = this.rail.tabs.find((candidate) => candidate.id === id);
    if (!tab || !tab.sleeping) return;
    let next = model.setTabSleeping(this.rail, id, false);
    if (activate) next = model.setActive(next, id);
    this.edit(next);
    void this.start(id, false);
    if (activate) this.terminals.focus();
  }

  /** Moves to the next or previous tab in the rail. */
  cycle(step: 1 | -1): void {
    const tab = model.tabAt(this.rail, step);
    if (tab !== null) this.activate(tab);
  }

  private showActive(): void {
    const tab = this.rail.activeTab;
    const active = tab === null ? null : (this.rail.tabs.find((candidate) => candidate.id === tab) ?? null);
    this.terminals.show(active?.sleeping ? null : tab);
    backend.tabOpened(tab).catch(ignored('reporting the visible tab'));
    if (tab !== null && !this.telemetry[tab]) {
      backend
        .tabTelemetry(tab)
        .then((value) => {
          if (value && this.sessions[tab]) this.telemetry[tab] = value;
        })
        .catch(() => {});
    }
  }

  /** Sends a slash command or snippet to `id`'s terminal and refocuses it. */
  sendCommand(id: string, command: string): void {
    const trimmed = command.trim();
    if (!trimmed) return;
    backend.writeTerminal(id, `${trimmed}\r`).catch(ignored('sending a command'));
    this.terminals.focus();
  }

  /** Sends the agent's native clear/reset command to the tab's terminal. */
  clearTab(id: string): void {
    const tab = this.rail.tabs.find((candidate) => candidate.id === id);
    if (!tab) return;
    const command = clearCommand(tab.agent);
    if (!command) return;
    this.sendCommand(id, command);
  }

  /**
   * Starts a tab's session, or starts it again: its saved conversation where
   * there is one, or a new one when `fresh`. With `pace`, returns only once
   * the program has printed something, has ended, or `pace` ms have passed.
   */
  async start(id: string, fresh = false, pace = 0): Promise<void> {
    const tab = this.rail.tabs.find((candidate) => candidate.id === id);
    if (!tab) return;
    const number = (this.starts.get(id) ?? 0) + 1;
    this.starts.set(id, number);
    const latest = () => this.starts.get(id) === number && this.sessions[id] !== undefined;
    this.sessions[id] = { ...NEW_SESSION };
    const view = this.terminals.start(id, tab.agent);
    if (fresh) this.picked.delete(id);
    const resume = this.picked.get(id) ?? null;
    let heard = () => {};
    const heardFirst = new Promise<void>((resolve) => (heard = resolve));
    try {
      await backend.startSession(
        tab,
        { fresh, resume },
        view.size,
        (bytes) => {
          heard();
          view.output(bytes);
        },
        (event) => {
          heard();
          if (latest()) this.heardTerminal(id, event);
        },
      );
      if (latest()) this.picked.delete(id);
      view.started();
      if (pace > 0) {
        let timer = 0;
        await Promise.race([
          heardFirst,
          new Promise<void>((resolve) => (timer = window.setTimeout(resolve, pace))),
        ]);
        clearTimeout(timer);
      }
    } catch (error) {
      if (!latest()) return;
      this.sessions[id] = {
        status: { kind: 'failed', code: -1 },
        marked: false,
        problem: { kind: 'startFailed', message: String(error) },
      };
    }
  }

  /** Opens the new-tab picker, from a group or from the visible tab's. */
  openPicker(group: string | null = null, folder: string | null = null): void {
    this.picker = { folder: folder ?? model.startFolder(this.rail, group), group };
  }

  /**
   * Adds a tab as the picker chose it and starts its session: the conversation
   * `resume`, or a new one when null.
   */
  openTab(spec: model.NewTab, resume: string | null = null): void {
    this.picker = null;
    const { rail, tab } = model.addTab(this.rail, spec, () => crypto.randomUUID());
    this.sessions[tab.id] = { ...NEW_SESSION };
    if (resume !== null) this.picked.set(tab.id, resume);
    this.edit(rail);
    void this.start(tab.id, resume === null);
    this.refocus();
  }

  private heardStatus({ tab, status, marked }: StatusUpdate): void {
    const session = this.sessions[tab];
    // A closed tab, or the "starting" of a start that then failed.
    if (!session || session.problem?.kind === 'startFailed') return;
    const wasMarked = session.marked;
    session.status = status;
    session.marked = marked;
    if (!this.muted && !wasMarked && marked && (status.kind === 'waiting' || status.kind === 'failed')) {
      playChime(status.kind);
    }
    if (status.kind === 'finished') void this.refreshBranches();
    if (status.kind === 'ended' || status.kind === 'failed') this.terminals.stopped(tab);
  }

  private heardTerminal(tab: string, event: TerminalEvent): void {
    const session = this.sessions[tab];
    if (event.kind === 'resumeFailed') {
      session.problem = { kind: 'resumeFailed' };
    } else if (event.class !== 'stoppedByApp') {
      session.status =
        event.class === 'endedByUser' ? { kind: 'ended' } : { kind: 'failed', code: event.code };
      this.terminals.stopped(tab);
    }
  }

  /** Closes a tab, asking first while its program runs. */
  requestClose(id: string): void {
    const tab = this.rail.tabs.find((candidate) => candidate.id === id);
    if (!tab) return;
    if (!this.running(id)) {
      this.close(id);
      return;
    }
    this.question = {
      title: 'Close this tab?',
      message: `"${tab.title}" is still running. Closing the tab ends its program.`,
      action: 'Close tab',
      confirmed: () => this.close(id),
    };
  }

  private close(id: string): void {
    this.end(id);
    this.edit(model.closeTab(this.rail, id));
    this.forget(id);
  }

  /** Deletes a group, asking first if it holds tabs, which are closed. */
  requestDeleteGroup(id: string): void {
    const group = this.rail.groups.find((candidate) => candidate.id === id);
    if (!group) return;
    const count = model.tabsIn(this.rail, id).length;
    if (count === 0) {
      this.deleteGroup(id);
      return;
    }
    this.question = {
      title: `Delete the group "${group.name}"?`,
      message:
        count === 1
          ? 'Its tab is closed, and its program ended.'
          : `Its ${count} tabs are closed, and their programs ended.`,
      action: 'Delete group',
      confirmed: () => this.deleteGroup(id),
    };
  }

  private deleteGroup(id: string): void {
    const { rail, closed } = model.deleteGroup(this.rail, id);
    for (const tab of closed) this.end(tab);
    this.edit(rail);
    for (const tab of closed) this.forget(tab);
  }

  private end(tab: string): void {
    backend.stopTerminal(tab).catch(ignored('ending the program'));
  }

  private forget(tab: string): void {
    this.terminals.remove(tab);
    this.picked.delete(tab);
    delete this.sessions[tab];
    delete this.telemetry[tab];
  }

  /** Answers the open question. */
  answer(yes: boolean): void {
    const question = this.question;
    this.question = null;
    if (yes) question?.confirmed();
    this.refocus();
  }

  closePicker(): void {
    this.picker = null;
    this.refocus();
  }

  /** Gives the keyboard back to the terminal once a dialog has left the page. */
  private refocus(): void {
    // Until then nothing outside the dialog can take it.
    void tick().then(() => this.terminals.focus());
  }
}
