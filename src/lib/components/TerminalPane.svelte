<script lang="ts">
  import { onMount } from 'svelte';
  import type { Deck } from '../deck.svelte.ts';
  import Banner from './Banner.svelte';
  import SessionHud from './SessionHud.svelte';

  let { deck }: { deck: Deck } = $props();

  let views: HTMLDivElement;

  // Runs before the app loads its tabs: a child mounts before its parent.
  onMount(() => deck.terminals.attach(views));
</script>

<div class="pane">
  <SessionHud {deck} />
  <div class="views" bind:this={views}></div>
  {#if deck.rail.activeTab === null}
    <p class="empty">No tabs open.</p>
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
</style>
