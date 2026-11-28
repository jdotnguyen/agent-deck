<script lang="ts">
  // What the visible tab's session needs from the user once it has stopped.
  import type { Deck } from '../deck.svelte.ts';

  let { deck }: { deck: Deck } = $props();

  const tab = $derived(deck.rail.activeTab);

  const banner = $derived.by(() => {
    if (tab === null) return null;
    const session = deck.sessions[tab];
    if (!session) return null;
    const again = { label: 'Start again', fresh: false };
    switch (session.problem?.kind) {
      case 'resumeFailed':
        return {
          failed: true,
          message: 'The saved conversation no longer exists.',
          start: { label: 'Start fresh', fresh: true },
        };
      case 'startFailed':
        return { failed: true, message: session.problem.message, start: again };
    }
    const status = session.status;
    if (status.kind === 'ended') return { failed: false, message: 'Session ended.', start: again };
    if (status.kind === 'failed') {
      const message = `The program failed with exit code ${status.code}.`;
      return { failed: true, message, start: again };
    }
    return null;
  });

  function start(id: string, fresh: boolean) {
    void deck.start(id, fresh);
    deck.terminals.focus();
  }
</script>

{#if tab !== null && banner}
  <div class="banner" class:failed={banner.failed} role="status">
    <span>{banner.message}</span>
    <button type="button" onclick={() => start(tab, banner.start.fresh)}
      >{banner.start.label}</button
    >
    <button type="button" onclick={() => deck.requestClose(tab)}>Close tab</button>
  </div>
{/if}

<style>
  /* Below the terminal, so it covers none of the program's last lines. */
  .banner {
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 8px 12px;
    border-top: 2px solid #6b7482;
    background: #1d222a;
  }

  .failed {
    border-top-color: #ff6174;
  }

  span {
    flex: 1;
    overflow-wrap: anywhere;
  }

  button {
    padding: 4px 10px;
    border: 1px solid #333a45;
    border-radius: 4px;
    background: #2b323d;
    color: inherit;
    font: inherit;
    white-space: nowrap;
  }

  button:hover {
    background: #3a434f;
  }
</style>
