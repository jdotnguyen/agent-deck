<script lang="ts">
  import { onMount } from 'svelte';
  import type { Deck } from '../deck.svelte.ts';
  import { clearCommand } from '../hud.ts';
  import { filterPalette, type PaletteItem } from '../palette.ts';
  import { AGENT_NAMES, railOrder, repoName } from '../rail.ts';
  import Dialog from './Dialog.svelte';

  let {
    deck,
    toggleRail,
    openSettings,
    close,
  }: { deck: Deck; toggleRail: () => void; openSettings: () => void; close: () => void } = $props();

  let query = $state('');
  let selected = $state(0);
  let input: HTMLInputElement;

  const allItems = $derived.by((): PaletteItem[] => {
    const items: PaletteItem[] = [];
    const groupsById = new Map(deck.rail.groups.map((g) => [g.id, g.name]));

    for (const tab of railOrder(deck.rail)) {
      const groupName = groupsById.get(tab.group) ?? '';
      const sleeping = tab.sleeping ? ' · sleeping' : '';
      items.push({
        id: `tab:${tab.id}`,
        kind: 'tab',
        label: tab.title,
        detail: `${AGENT_NAMES[tab.agent]} · ${groupName || repoName(tab.folder)}${sleeping}`,
        keywords: `${tab.folder} ${tab.agent} ${groupName}`,
        run: () => deck.activate(tab.id),
      });
    }

    for (const group of deck.rail.groups) {
      items.push({
        id: `group:${group.id}`,
        kind: 'group',
        label: `New tab in ${group.name}`,
        detail: group.repo ?? 'Group',
        keywords: `group ${group.name} ${group.repo ?? ''}`,
        run: () => deck.openPicker(group.id),
      });
    }

    for (const path of deck.rail.recentFolders) {
      items.push({
        id: `project:${path}`,
        kind: 'project',
        label: `Open project: ${repoName(path)}`,
        detail: path,
        keywords: `recent project ${path}`,
        run: () => deck.openPicker(null, path),
      });
    }

    items.push({
      id: 'action:new-tab',
      kind: 'action',
      label: 'New tab',
      detail: 'Ctrl+Shift+T',
      keywords: 'open picker',
      run: () => deck.openPicker(),
    });

    items.push({
      id: 'action:sleep-inactive',
      kind: 'action',
      label: 'Sleep inactive tabs',
      detail: 'Free RAM from background tabs',
      keywords: 'hibernate pause ram',
      run: () => deck.sleepInactive(),
    });

    const active = deck.rail.tabs.find((t) => t.id === deck.rail.activeTab);
    if (active && !active.sleeping) {
      items.push({
        id: 'action:copy-output',
        kind: 'action',
        label: 'Copy terminal output',
        detail: active.title,
        keywords: 'clipboard buffer transcript',
        run: () => deck.copyOutput(active.id),
      });
    }
    if (active && clearCommand(active.agent) && deck.running(active.id)) {
      items.push({
        id: 'action:clear-tab',
        kind: 'action',
        label: 'Clear current tab',
        detail: clearCommand(active.agent) ?? '',
        keywords: 'reset conversation new',
        run: () => deck.clearTab(active.id),
      });
    }

    items.push({
      id: 'action:toggle-rail',
      kind: 'action',
      label: 'Toggle tab rail',
      detail: 'Show or hide the left sidebar',
      keywords: 'sidebar hide show',
      run: () => toggleRail(),
    });

    items.push({
      id: 'action:settings',
      kind: 'action',
      label: 'Settings',
      detail: 'Ctrl+,',
      keywords: 'preferences thresholds snippets scrollback',
      run: () => openSettings(),
    });

    return items;
  });

  const results = $derived(filterPalette(allItems, query));

  $effect(() => {
    void query;
    selected = 0;
  });

  onMount(() => {
    input?.focus();
  });

  function choose(item: PaletteItem) {
    close();
    item.run();
  }

  function keys(event: KeyboardEvent) {
    if (event.key === 'ArrowDown') {
      event.preventDefault();
      if (results.length > 0) selected = (selected + 1) % results.length;
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      if (results.length > 0) selected = (selected - 1 + results.length) % results.length;
    } else if (event.key === 'Enter') {
      event.preventDefault();
      const hit = results[selected];
      if (hit) choose(hit);
    }
  }
</script>

<Dialog title="Command palette" wide dismiss={close}>
  <div class="palette" onkeydown={keys} role="presentation">
    <input
      bind:this={input}
      bind:value={query}
      type="text"
      aria-label="Search tabs, projects, and commands"
      placeholder="Jump to tab, group, project, or action…"
    />
    <div class="list" role="listbox" aria-label="Results">
      {#if results.length === 0}
        <p class="none">No matches.</p>
      {:else}
        {#each results as item, index (item.id)}
          <button
            type="button"
            class="row"
            class:selected={index === selected}
            role="option"
            aria-selected={index === selected}
            onmouseenter={() => (selected = index)}
            onclick={() => choose(item)}
          >
            <span class="kind">{item.kind}</span>
            <span class="label">{item.label}</span>
            <span class="detail">{item.detail}</span>
          </button>
        {/each}
      {/if}
    </div>
  </div>
</Dialog>

<style>
  .palette {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  input {
    width: 100%;
    box-sizing: border-box;
    padding: 7px 10px;
    border: 1px solid #333a45;
    border-radius: 4px;
    background: #161a20;
    color: inherit;
    font: inherit;
    font-size: 13px;
  }

  .list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: 280px;
    overflow: auto;
  }

  .row {
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 6px 8px;
    border: 0;
    border-radius: 4px;
    background: none;
    color: inherit;
    font: inherit;
    font-size: 13px;
    text-align: left;
  }

  .row.selected {
    background: #29313d;
  }

  .kind {
    width: 52px;
    flex: none;
    color: #8b95a3;
    font-size: 11px;
    text-transform: uppercase;
  }

  .label {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .detail {
    max-width: 180px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: #8b95a3;
    font-size: 12px;
  }

  .none {
    margin: 8px 0;
    color: #8b95a3;
    text-align: center;
  }
</style>
