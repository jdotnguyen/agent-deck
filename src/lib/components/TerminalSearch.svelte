<script lang="ts">
  import { onMount } from 'svelte';
  import type { Deck } from '../deck.svelte.ts';

  let { deck, close }: { deck: Deck; close: () => void } = $props();

  let query = $state('');
  let caseSensitive = $state(false);
  let matched = $state<boolean | null>(null);
  let input: HTMLInputElement;

  onMount(() => {
    input?.focus();
    input?.select();
    return () => deck.terminals.clearSearch();
  });

  function next() {
    matched = query ? deck.terminals.findNext(query, caseSensitive) : null;
  }

  function prev() {
    matched = query ? deck.terminals.findPrevious(query, caseSensitive) : null;
  }

  $effect(() => {
    void query;
    void caseSensitive;
    if (!query) {
      deck.terminals.clearSearch();
      matched = null;
    } else {
      matched = deck.terminals.findNext(query, caseSensitive);
    }
  });

  function keys(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      close();
    } else if (event.key === 'Enter') {
      event.preventDefault();
      if (event.shiftKey) prev();
      else next();
    }
  }
</script>

<div class="search" role="search" aria-label="Find in terminal" onkeydown={keys}>
  <input
    bind:this={input}
    bind:value={query}
    type="text"
    class:miss={matched === false}
    aria-label="Find text"
    placeholder="Find in terminal…"
  />
  <button
    type="button"
    class:active={caseSensitive}
    aria-label="Match case"
    aria-pressed={caseSensitive}
    title="Match case"
    onclick={() => (caseSensitive = !caseSensitive)}>Aa</button
  >
  <button type="button" aria-label="Previous match" title="Previous match (Shift+Enter)" onclick={prev}
    >↑</button
  >
  <button type="button" aria-label="Next match" title="Next match (Enter)" onclick={next}>↓</button>
  <button type="button" aria-label="Close find" title="Close (Escape)" onclick={close}>×</button>
</div>

<style>
  .search {
    position: absolute;
    top: 6px;
    right: 12px;
    z-index: 8;
    display: flex;
    gap: 4px;
    align-items: center;
    padding: 4px 6px;
    border: 1px solid #333a45;
    border-radius: 5px;
    background: #1d222a;
    box-shadow: 0 6px 18px rgb(0 0 0 / 45%);
    font-size: 12px;
  }

  input {
    width: 190px;
    padding: 3px 6px;
    border: 1px solid #333a45;
    border-radius: 3px;
    background: #12161c;
    color: inherit;
    font: inherit;
  }

  input.miss {
    border-color: #a53947;
  }

  button {
    padding: 2px 6px;
    border: 1px solid transparent;
    border-radius: 3px;
    background: none;
    color: #c9d1dc;
    font: inherit;
  }

  button:hover {
    background: #2b323d;
  }

  button.active {
    border-color: #2f6fb3;
    background: #1f4d80;
    color: #fff;
  }
</style>
