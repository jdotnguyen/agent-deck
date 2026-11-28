<script lang="ts">
  import type { Deck } from '../deck.svelte.ts';
  import { repoName } from '../rail.ts';
  import type { Tab } from '../types.ts';
  import AgentIcon from './AgentIcon.svelte';
  import InlineName from './InlineName.svelte';
  import StatusMark from './StatusMark.svelte';

  let {
    deck,
    tab,
    renaming,
    rename,
    renamed,
  }: {
    deck: Deck;
    tab: Tab;
    renaming: boolean;
    rename: () => void;
    renamed: (title: string | null) => void;
  } = $props();

  const session = $derived(deck.sessions[tab.id]);
  const active = $derived(deck.rail.activeTab === tab.id);
</script>

<div class="tab" class:active class:marked={session?.marked} class:sleeping={tab.sleeping}>
  {#if renaming}
    <div class="main">
      <AgentIcon agent={tab.agent} />
      <InlineName value={tab.title} label="Tab name" done={renamed} />
    </div>
  {:else}
    <button
      type="button"
      class="main"
      aria-current={active ? 'page' : undefined}
      onclick={() => deck.activate(tab.id)}
      ondblclick={rename}
    >
      <AgentIcon agent={tab.agent} />
      <span class="names">
        <span class="title">{tab.title}</span>
        <span class="repo" title={tab.folder}>{repoName(tab.folder)}</span>
      </span>
      {#if tab.pinned}
        <span class="pin" title="Pinned (stays awake)" aria-label="pinned">📌</span>
      {/if}
      <StatusMark status={deck.status(tab.id).kind} />
    </button>
    <button
      type="button"
      class="close"
      aria-label="Close {tab.title}"
      title="Close tab (Ctrl+Shift+W)"
      onclick={() => deck.requestClose(tab.id)}>×</button
    >
  {/if}
</div>

<style>
  .tab {
    display: flex;
    align-items: center;
    border-left: 3px solid transparent;
    border-radius: 4px;
  }

  .tab:hover {
    background: #1f252e;
  }

  .active,
  .active:hover {
    background: #29313d;
  }

  .marked {
    border-left-color: #ffc247;
  }

  .marked .title {
    font-weight: 700;
  }

  .sleeping {
    opacity: 0.65;
  }

  .main {
    display: flex;
    flex: 1;
    gap: 8px;
    align-items: center;
    min-width: 0;
    padding: 5px 4px 5px 6px;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
  }

  .names {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  .title,
  .repo {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .repo {
    font-size: 11px;
    color: #8b95a3;
  }

  .pin {
    font-size: 10px;
    line-height: 1;
    opacity: 0.75;
  }

  .close {
    width: 20px;
    margin-right: 2px;
    padding: 0;
    border: 0;
    border-radius: 3px;
    background: none;
    color: #8b95a3;
    font-size: 16px;
    opacity: 0;
  }

  .tab:hover .close,
  .close:focus-visible {
    opacity: 1;
  }

  .close:hover {
    background: #3a434f;
    color: #d8dee6;
  }
</style>
