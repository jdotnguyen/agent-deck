// The terminal view: one xterm per tab, stacked in one pane, with the WebGL
// renderer on the visible one only (design.md, "One xterm per tab").
//
// A hidden tab's xterm keeps taking its output, so its buffer stays current. It
// is attached to the page only when first shown.

import { FitAddon } from '@xterm/addon-fit';
import { SearchAddon } from '@xterm/addon-search';
import { WebglAddon } from '@xterm/addon-webgl';
import { Terminal } from '@xterm/xterm';
import '@xterm/xterm/css/xterm.css';
import { isShiftEnter, newlineFor } from './newline.ts';
import type { Agent, Size } from './types.ts';

/** Used only if a session starts before the pane has ever had a size. */
const FALLBACK_SIZE: Size = { cols: 80, rows: 24 };

interface View {
  terminal: Terminal;
  fit: FitAddon;
  search: SearchAddon;
  element: HTMLDivElement;
  webgl: WebglAddon | null;
  /** Counts the session's starts, to drop an earlier program's output. */
  run: number;
  /** The size the program was last told; null while it is not running. */
  told: Size | null;
  /** What runs in it, which decides what Shift+Enter sends. */
  agent: Agent | null;
}

export interface TerminalHandlers {
  /** The user typed or pasted into a tab. */
  input(tab: string, data: string): void;
  /** A running program is to be told its console's new size. */
  resize(tab: string, size: Size): void;
}

export class Terminals {
  scrollback = 5_000;
  fontSize = 14;

  setScrollback(lines: number): void {
    this.scrollback = lines;
    for (const view of this.views.values()) {
      view.terminal.options.scrollback = lines;
    }
  }

  setFontSize(size: number): void {
    this.fontSize = size;
    for (const view of this.views.values()) {
      view.terminal.options.fontSize = size;
    }
    this.fit();
  }

  findNext(query: string, caseSensitive = false): boolean {
    if (!query || this.visible === null) return false;
    return this.views.get(this.visible)?.search.findNext(query, { caseSensitive }) ?? false;
  }

  findPrevious(query: string, caseSensitive = false): boolean {
    if (!query || this.visible === null) return false;
    return this.views.get(this.visible)?.search.findPrevious(query, { caseSensitive }) ?? false;
  }

  clearSearch(): void {
    if (this.visible === null) return;
    this.views.get(this.visible)?.search.clearDecorations();
  }

  /** Reads the full text currently in `tab`'s active terminal buffer. */
  readBuffer(tab: string): string {
    const view = this.views.get(tab);
    if (!view) return '';
    const buf = view.terminal.buffer.active;
    const lines: string[] = [];
    for (let i = 0; i < buf.length; i++) {
      const line = buf.getLine(i);
      if (!line) continue;
      const text = line.translateToString(true);
      if (line.isWrapped && lines.length > 0) lines[lines.length - 1] += text;
      else lines.push(text);
    }
    while (lines.length > 0 && lines[lines.length - 1] === '') lines.pop();
    return lines.join('\n');
  }
  private views = new Map<string, View>();
  private pane: HTMLElement | null = null;
  private visible: string | null = null;
  private paneSize: Size | null = null;
  private frame = 0;

  constructor(private handlers: TerminalHandlers) {}

  /** Puts the terminals in `pane` and follows its size. Returns the undoing. */
  attach(pane: HTMLElement): () => void {
    this.pane = pane;
    // Measured on the next frame, once the layout has settled.
    const observer = new ResizeObserver(() => {
      cancelAnimationFrame(this.frame);
      this.frame = requestAnimationFrame(() => this.fit());
    });
    observer.observe(pane);
    return () => {
      observer.disconnect();
      cancelAnimationFrame(this.frame);
      for (const tab of [...this.views.keys()]) this.remove(tab);
      this.pane = null;
    };
  }

  /** Shows `tab`'s terminal, or none, and gives it the keyboard. */
  show(tab: string | null): void {
    if (this.visible !== tab) {
      this.hide();
      this.visible = tab;
    }
    if (tab === null || !this.pane) return;
    const view = this.view(tab);
    view.element.hidden = false;
    // `open` measures the font, so it needs an element on screen.
    if (!view.terminal.element) view.terminal.open(view.element);
    this.attachWebgl(view);
    this.fit();
    view.terminal.focus();
  }

  focus(): void {
    if (this.visible !== null) this.views.get(this.visible)?.terminal.focus();
  }

  /** Types `text` into `tab` as a paste, so a program that asks for it sees one. */
  paste(tab: string, text: string): void {
    const view = this.views.get(tab);
    if (!view || text === '') return;
    view.terminal.paste(text);
    if (this.visible === tab) view.terminal.focus();
  }

  /**
   * Clears `tab`'s terminal for a program about to start. Returns the size to
   * start it at, where to send its output, and what to call once it runs.
   */
  start(
    tab: string,
    agent: Agent,
  ): { size: Size; output(bytes: Uint8Array): void; started(): void } {
    const view = this.view(tab);
    const run = ++view.run;
    view.told = null;
    view.agent = agent;
    view.terminal.reset();
    // A hidden tab takes the size it will have when shown.
    const size = this.paneSize ?? FALLBACK_SIZE;
    view.terminal.resize(size.cols, size.rows);
    return {
      size,
      output: (bytes) => {
        if (view.run === run && this.views.get(tab) === view) view.terminal.write(bytes);
      },
      started: () => {
        if (view.run !== run || this.views.get(tab) !== view) return;
        view.told = size;
        // The pane may have changed size while the program was starting.
        this.tell(tab, view);
      },
    };
  }

  /** The program has ended, so it is told no more sizes. */
  stopped(tab: string): void {
    const view = this.views.get(tab);
    if (view) view.told = null;
  }

  remove(tab: string): void {
    const view = this.views.get(tab);
    if (!view) return;
    if (this.visible === tab) this.visible = null;
    this.detachWebgl(view);
    view.terminal.dispose();
    view.element.remove();
    this.views.delete(tab);
  }

  private view(tab: string): View {
    const existing = this.views.get(tab);
    if (existing) return existing;
    if (!this.pane) throw new Error('the terminal pane is not on the page');

    const element = document.createElement('div');
    // Not `terminal`, which is xterm's own class.
    element.className = 'terminal-view';
    element.dataset.tab = tab;
    element.hidden = true;
    this.pane.append(element);

    const terminal = new Terminal({
      scrollback: this.scrollback,
      fontFamily: "'Cascadia Mono', Consolas, monospace",
      fontSize: this.fontSize,
      cursorBlink: true,
      theme: { background: '#0f1216', foreground: '#d8dee6' },
      // Windows 11's console, whose line wrapping xterm has to allow for.
      windowsPty: { backend: 'conpty', buildNumber: 22000 },
    });
    const fit = new FitAddon();
    const search = new SearchAddon();
    terminal.loadAddon(fit);
    terminal.loadAddon(search);
    terminal.onData((data) => this.handlers.input(tab, data));
    // Old-style mouse reports. Bytes above 127 cannot be sent as text.
    terminal.onBinary((data) => {
      if (/^[\x00-\x7f]*$/.test(data)) this.handlers.input(tab, data);
    });
    const view: View = {
      terminal,
      fit,
      search,
      element,
      webgl: null,
      run: 0,
      told: null,
      agent: null,
    };
    terminal.attachCustomKeyEventHandler(
      (event) => this.newlineKey(tab, view, event) && clipboardKey(terminal, event),
    );
    this.views.set(tab, view);
    return view;
  }

  /**
   * Shift+Enter in an agent tab starts a new line in the prompt rather than
   * sending it. Returning false leaves the key out of xterm.
   */
  private newlineKey(tab: string, view: View, event: KeyboardEvent): boolean {
    if (!isShiftEnter(event)) return true;
    const newline = view.agent === null ? null : newlineFor(view.agent);
    if (newline === null) return true;
    // Cancelling the keydown also stops the keypress, which xterm would send as `\r`.
    event.preventDefault();
    if (event.type === 'keydown') this.handlers.input(tab, newline);
    return false;
  }

  private hide(): void {
    if (this.visible === null) return;
    const view = this.views.get(this.visible);
    if (!view) return;
    view.element.hidden = true;
    this.detachWebgl(view);
  }

  private attachWebgl(view: View): void {
    if (view.webgl) return;
    try {
      const webgl = new WebglAddon();
      webgl.onContextLoss(() => this.detachWebgl(view));
      view.terminal.loadAddon(webgl);
      view.webgl = webgl;
    } catch (error) {
      // xterm's own renderer draws instead.
      console.warn('no WebGL renderer:', error);
    }
  }

  private detachWebgl(view: View): void {
    const webgl = view.webgl;
    if (!webgl) return;
    view.webgl = null;
    // The addon drops its canvas but leaves the context to the garbage
    // collector, and a page may hold only about 16, so it is given up here.
    const contexts = [...view.element.querySelectorAll('canvas')].map((canvas) =>
      canvas.getContext('webgl2'),
    );
    webgl.dispose();
    for (const context of contexts) context?.getExtension('WEBGL_lose_context')?.loseContext();
  }

  /** Fits the visible terminal to the pane, and tells its program. */
  private fit(): void {
    const tab = this.visible;
    const view = tab === null ? undefined : this.views.get(tab);
    if (tab === null || !view?.terminal.element) return;
    // A pane with no area, as a minimised window may have, would be fitted to
    // the smallest console there is, and the program redrawn at that.
    if (!this.pane?.clientWidth || !this.pane.clientHeight) return;
    const size = view.fit.proposeDimensions();
    if (!size || !(size.cols > 0) || !(size.rows > 0)) return;
    this.paneSize = { cols: size.cols, rows: size.rows };
    view.terminal.resize(size.cols, size.rows);
    this.tell(tab, view);
  }

  private tell(tab: string, view: View): void {
    const { cols, rows } = view.terminal;
    if (!view.told || (view.told.cols === cols && view.told.rows === rows)) return;
    view.told = { cols, rows };
    this.handlers.resize(tab, view.told);
  }
}

/**
 * Copy and paste as in Windows Terminal: Ctrl+V and Ctrl+Shift+V paste, Ctrl+C
 * copies when text is selected and interrupts otherwise, and Ctrl+Shift+C
 * copies. Returning false leaves the key to the browser rather than the program.
 */
function clipboardKey(terminal: Terminal, event: KeyboardEvent): boolean {
  if (event.type !== 'keydown' || !event.ctrlKey || event.altKey) return true;
  const key = event.key.toLowerCase();
  // The browser's paste event is xterm's to handle.
  if (key === 'v') return false;
  if (key !== 'c') return true;
  if (event.shiftKey) {
    event.preventDefault();
    if (terminal.hasSelection()) void navigator.clipboard.writeText(terminal.getSelection());
    return false;
  }
  if (!terminal.hasSelection()) return true;
  // The browser's copy event follows, which xterm fills from the selection.
  // This listener comes after xterm's own, so it clears what has been copied.
  terminal.element?.addEventListener('copy', () => terminal.clearSelection(), { once: true });
  return false;
}
