// Shift+Enter in an agent tab: a new line in the prompt rather than a send.
//
// xterm sends `\r` for Enter and Shift+Enter alike. Esc then CR is what the
// agents read as Alt+Enter, a new line; checked through ConPTY for Claude
// Code, Codex and Antigravity (openspec idle-and-input-polish, design.md).

import type { Agent } from './types.ts';

/** What Shift+Enter sends to `agent`, or null to leave the key to xterm. */
export function newlineFor(agent: Agent): string | null {
  switch (agent) {
    case 'claude':
    case 'codex':
    case 'antigravity':
      return '\x1b\r';
    case 'shell':
      return null;
  }
}

/** Whether `event` is Shift+Enter with no other modifier. */
export function isShiftEnter(event: KeyboardEvent): boolean {
  return (
    event.key === 'Enter' && event.shiftKey && !event.ctrlKey && !event.altKey && !event.metaKey
  );
}
