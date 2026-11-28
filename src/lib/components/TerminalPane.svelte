<script lang="ts">
  import { onMount } from 'svelte';
  import type { Deck } from '../deck.svelte.ts';
  import Banner from './Banner.svelte';
  import SessionHud from './SessionHud.svelte';
  import TerminalSearch from './TerminalSearch.svelte';

  let {
    deck,
    searchOpen,
    closeSearch,
  }: { deck: Deck; searchOpen: boolean; closeSearch: () => void } = $props();

  let views: HTMLDivElement;

  const activeTab = $derived(
    deck.rail.tabs.find((candidate) => candidate.id === deck.rail.activeTab) ?? null,
  );

  // Runs before the app loads its tabs: a child mounts before its parent.
  onMount(() => deck.terminals.attach(views));
</script>

<div class="pane">
  <SessionHud {deck} />
  <div class="views" bind:this={views}>
    {#if searchOpen && activeTab && !activeTab.sleeping}
      <TerminalSearch {deck} close={closeSearch} />
    {/if}
  </div>
  {#if deck.rail.activeTab === null}
    <p class="empty">No tabs open.</p>
  {:else if activeTab?.sleeping}
    <div class="empty sleeping-notice">
      <p>This tab is sleeping.</p>
      <button type="button" onclick={() => deck.wakeTab(activeTab.id, true)}>Wake</button>
    </div>
  {/if}
  <Banner {deck} />
</div>

<style>
  .pane {
    position: relative;
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  .views {
    position: relative;
    flex: 1;
    min-height: 0;
  }

  /* One xterm per tab, all in the same place. Made by `terminals.ts`. */
  .views :global(.terminal-view) {
    position: absolute;
    inset: 4px 0 0 6px;
  }

  .empty {
    position: absolute;
    top: 40%;
    right: 0;
    left: 0;
    margin: 0;
    color: #8b95a3;
    text-align: center;
  }

  .sleeping-notice button {
    margin-top: 8px;
    padding: 5px 14px;
    border: 1px solid #333a45;
    border-radius: 4px;
    background: #1d222a;
    color: #d8dee6;
    font: inherit;
  }
</style>
