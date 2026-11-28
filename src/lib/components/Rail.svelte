<script lang="ts">
  import * as backend from '../backend.ts';
  import type { Deck } from '../deck.svelte.ts';
  import * as model from '../rail.ts';
  import type { Group, Tab } from '../types.ts';
  import InlineName from './InlineName.svelte';
  import Menu from './Menu.svelte';
  import StatusMark from './StatusMark.svelte';
  import TabRow from './TabRow.svelte';

  let {
    deck,
    hide,
    openSettings,
  }: { deck: Deck; hide: () => void; openSettings: () => void } = $props();

  interface Subject {
    kind: 'tab' | 'group';
    id: string;
  }

  /** Where a drop would put what is being dragged. */
  type Target =
    | { kind: 'tab'; group: string; before: string | null }
    | { kind: 'group'; before: string | null };

  let renaming = $state<Subject | null>(null);
  let menu = $state<(Subject & { x: number; y: number }) | null>(null);
  let dragged = $state<Subject | null>(null);
  let target = $state<Target | null>(null);

  const isRenaming = (kind: Subject['kind'], id: string) =>
    renaming?.kind === kind && renaming.id === id;

  function renamed(name: string | null) {
    const subject = renaming;
    renaming = null;
    if (subject && name !== null) {
      const edit = subject.kind === 'tab' ? model.renameTab : model.renameGroup;
      deck.edit(edit(deck.rail, subject.id, name));
    }
    deck.terminals.focus();
  }

  function newGroup() {
    const { rail, group } = model.createGroup(deck.rail, 'New group', () => crypto.randomUUID());
    deck.edit(rail);
    renaming = { kind: 'group', id: group.id };
  }

  function openMenu(event: MouseEvent, kind: Subject['kind'], id: string) {
    event.preventDefault();
    // The menu key sends no pointer position.
    const element = event.currentTarget as HTMLElement;
    const box = element.getBoundingClientRect();
    const pointed = event.clientX > 0 || event.clientY > 0;
    menu = {
      kind,
      id,
      x: pointed ? event.clientX : box.left + 16,
      y: pointed ? event.clientY : box.bottom,
    };
  }

  async function pickGroupFolder(id: string) {
    const current = deck.rail.groups.find((group) => group.id === id)?.repo ?? '';
    try {
      const path = await backend.browseFolder(current);
      if (path !== null) deck.edit(model.setGroupRepo(deck.rail, id, path));
    } catch (error) {
      console.warn('choosing a group folder failed:', error);
    }
    deck.terminals.focus();
  }

  function menuItems({ kind, id }: Subject) {
    const rename = { label: 'Rename', run: () => (renaming = { kind, id }) };
    if (kind === 'tab') {
      const tab = deck.rail.tabs.find((candidate) => candidate.id === id);
      const sleepItem = tab?.sleeping
        ? { label: 'Wake', run: () => deck.wakeTab(id, true) }
        : { label: 'Sleep', run: () => deck.sleepTab(id) };
      const pinItem = tab?.pinned
        ? { label: 'Unpin', run: () => deck.pinTab(id, false) }
        : { label: 'Pin', run: () => deck.pinTab(id, true) };
      return [
        sleepItem,
        pinItem,
        { label: 'Duplicate', run: () => deck.duplicateTab(id) },
        ...(!tab?.sleeping ? [{ label: 'Copy output', run: () => deck.copyOutput(id) }] : []),
        rename,
        { label: 'Close tab', run: () => deck.requestClose(id) },
      ];
    }
    const group = deck.rail.groups.find((candidate) => candidate.id === id);
    const repoPath = group?.repo ?? null;
    const folderItems =
      repoPath == null
        ? [{ label: 'Set folder…', run: () => void pickGroupFolder(id) }]
        : [
            { label: 'Open in Explorer', run: () => deck.openFolder(repoPath) },
            {
              label: 'Copy folder path',
              run: () => {
                void navigator.clipboard.writeText(repoPath).catch(() => {});
                deck.terminals.focus();
              },
            },
            { label: 'Change folder…', run: () => void pickGroupFolder(id) },
            {
              label: 'Clear folder',
              run: () => {
                deck.edit(model.setGroupRepo(deck.rail, id, null));
                deck.terminals.focus();
              },
            },
          ];
    const hasAwake = model.tabsIn(deck.rail, id).some((tab) => !tab.sleeping);
    return [
      { label: 'New tab', run: () => deck.openPicker(id) },
      ...(hasAwake ? [{ label: 'Sleep group', run: () => deck.sleepGroup(id) }] : []),
      ...folderItems,
      rename,
      { label: 'Delete group', run: () => deck.requestDeleteGroup(id) },
    ];
  }

  function colorChoice({ kind, id }: Subject) {
    if (kind !== 'group') return undefined;
    return {
      chosen: deck.rail.groups.find((group) => group.id === id)?.color ?? null,
      pick: (color: model.GroupColor | null) => {
        deck.edit(model.setGroupColor(deck.rail, id, color));
        deck.terminals.focus();
      },
    };
  }

  // ------------------------------------------------------------ drag and drop

  function dragStart(event: DragEvent, kind: Subject['kind'], id: string) {
    event.stopPropagation();
    dragged = { kind, id };
    if (event.dataTransfer) {
      event.dataTransfer.effectAllowed = 'move';
      // A drag needs some data to start in every browser.
      event.dataTransfer.setData('application/x-agent-deck', id);
    }
  }

  function dragEnd() {
    dragged = null;
    target = null;
  }

  function over(event: DragEvent, next: Target) {
    event.preventDefault();
    event.stopPropagation();
    if (event.dataTransfer) event.dataTransfer.dropEffect = 'move';
    target = next;
  }

  const lowerHalf = (event: DragEvent) => {
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
    return event.clientY > box.top + box.height / 2;
  };

  /** Over a tab: before it, or after it in its lower half. */
  function overTab(event: DragEvent, tab: Tab) {
    if (dragged?.kind !== 'tab') return;
    const tabs = model.tabsIn(deck.rail, tab.group);
    const at = tabs.findIndex((candidate) => candidate.id === tab.id);
    const before = lowerHalf(event) ? (tabs[at + 1]?.id ?? null) : tab.id;
    over(event, { kind: 'tab', group: tab.group, before });
  }

  /** Over the rest of a group: a tab joins its end; a group goes beside it. */
  function overGroup(event: DragEvent, group: Group) {
    if (dragged?.kind === 'tab') {
      over(event, { kind: 'tab', group: group.id, before: null });
    } else if (dragged?.kind === 'group') {
      const at = deck.rail.groups.findIndex((candidate) => candidate.id === group.id);
      const before = lowerHalf(event) ? (deck.rail.groups[at + 1]?.id ?? null) : group.id;
      over(event, { kind: 'group', before });
    }
  }

  function drop(event: DragEvent) {
    event.preventDefault();
    event.stopPropagation();
    if (dragged && target) {
      deck.edit(
        target.kind === 'tab'
          ? model.moveTab(deck.rail, dragged.id, target.group, target.before)
          : model.moveGroup(deck.rail, dragged.id, target.before),
      );
    }
    dragEnd();
  }

  const insertsTab = (group: string, before: string | null) =>
    target?.kind === 'tab' && target.group === group && target.before === before;

  const insertsGroup = (before: string | null) =>
    target?.kind === 'group' && target.before === before;

  const urgentCount = $derived(
    deck.rail.tabs.filter((tab) => {
      const kind = deck.status(tab.id).kind;
      return kind === 'waiting' || kind === 'failed' || (deck.sessions[tab.id]?.marked && kind === 'finished');
    }).length,
  );
</script>

<div class="head">
  <button type="button" class="new-tab" onclick={() => deck.openPicker()}
    title="New tab (Ctrl+Shift+T)">+ New tab</button
  >
  <button type="button" onclick={newGroup}>New group</button>
  <button
    type="button"
    class="icon"
    aria-label={deck.muted ? 'Unmute alerts' : 'Mute alerts'}
    aria-pressed={deck.muted}
    title={deck.muted ? 'Unmute alert chime' : 'Mute alert chime'}
    onclick={() => {
      deck.toggleMuted();
      deck.terminals.focus();
    }}>{deck.muted ? '🔇' : '🔔'}</button
  >
  <button
    type="button"
    class="icon"
    aria-label="Settings"
    title="Settings (Ctrl+,)"
    onclick={openSettings}>⚙</button
  >
  <button
    type="button"
    class="icon"
    aria-label="Hide the tab rail"
    title="Hide the tab rail"
    onclick={hide}>«</button
  >
</div>

{#if urgentCount > 0}
  <button
    type="button"
    class="urgent-jump"
    title="Jump to next tab needing attention (Ctrl+Shift+U)"
    onclick={() => deck.jumpUrgent()}
  >
    {urgentCount} {urgentCount === 1 ? 'tab needs attention' : 'tabs need attention'}
  </button>
{/if}

{#if deck.loadError}
  <p class="error" role="alert">Could not load the saved tabs: {deck.loadError}</p>
{/if}

<div
  class="groups"
  role="list"
  ondragover={(event) => {
    if (dragged?.kind === 'group') over(event, { kind: 'group', before: null });
  }}
  ondrop={drop}
>
  {#each deck.rail.groups as group (group.id)}
    {@const summary = model.groupSummary(deck.rail, group.id, (id) => deck.status(id).kind)}
    {@const tabs = model.tabsIn(deck.rail, group.id)}
    {@const branch = group.repo ? (deck.branches[model.folderKey(group.repo)] ?? null) : null}
    <div
      class="group"
      class:insert-before={insertsGroup(group.id)}
      class:dragging={dragged?.id === group.id}
      role="listitem"
      aria-label="Group {group.name}"
      data-group={group.id}
      style:--group-color={group.color ? `var(--group-${group.color})` : null}
      ondragover={(event) => overGroup(event, group)}
      ondrop={drop}
    >
      <div
        class="header"
        class:colored={group.color !== null}
        class:holds-active={group.collapsed &&
          tabs.some((tab) => tab.id === deck.rail.activeTab)}
        class:drop-into={group.collapsed && insertsTab(group.id, null)}
        role="group"
        draggable={!isRenaming('group', group.id)}
        ondragstart={(event) => dragStart(event, 'group', group.id)}
        ondragend={dragEnd}
        oncontextmenu={(event) => openMenu(event, 'group', group.id)}
      >
        {#if isRenaming('group', group.id)}
          <InlineName value={group.name} label="Group name" done={renamed} />
        {:else}
          <button
            type="button"
            class="toggle"
            aria-expanded={!group.collapsed}
            title={group.repo ?? undefined}
            onclick={() => deck.edit(model.setCollapsed(deck.rail, group.id, !group.collapsed))}
          >
            <span class="chevron" aria-hidden="true">{group.collapsed ? '▸' : '▾'}</span>
            <span class="name">{group.name}</span>
            {#if branch}
              <span class="branch" title="Git branch: {branch}">{branch}</span>
            {/if}
            {#if group.collapsed}
              <span class="count" title="Tabs in this group">{summary.count}</span>
              {#if summary.status}<StatusMark status={summary.status} />{/if}
            {/if}
          </button>
          <button
            type="button"
            class="action"
            aria-label="New tab in {group.name}"
            title="New tab in {group.name}"
            onclick={() => deck.openPicker(group.id)}>+</button
          >
          <button
            type="button"
            class="action more"
            aria-label="Menu for {group.name}"
            aria-haspopup="menu"
            onclick={(event) => openMenu(event, 'group', group.id)}>⋯</button
          >
        {/if}
      </div>
      {#if !group.collapsed}
        <div class="tabs" role="list" class:insert-end={insertsTab(group.id, null)}>
          {#each tabs as tab (tab.id)}
            <div
              class="slot"
              class:insert-before={insertsTab(group.id, tab.id)}
              class:dragging={dragged?.id === tab.id}
              role="listitem"
              data-tab={tab.id}
              draggable={!isRenaming('tab', tab.id)}
              ondragstart={(event) => dragStart(event, 'tab', tab.id)}
              ondragend={dragEnd}
              ondragover={(event) => overTab(event, tab)}
              ondrop={drop}
              oncontextmenu={(event) => openMenu(event, 'tab', tab.id)}
            >
              <TabRow
                {deck}
                {tab}
                renaming={isRenaming('tab', tab.id)}
                rename={() => (renaming = { kind: 'tab', id: tab.id })}
                {renamed}
              />
            </div>
          {/each}
        </div>
      {/if}
    </div>
  {/each}
  <div class="end" class:insert-before={insertsGroup(null)}></div>
</div>

{#if menu}
  {@const subject = menu}
  <Menu
    x={subject.x}
    y={subject.y}
    label={subject.kind === 'tab' ? 'Tab' : 'Group'}
    items={menuItems(subject)}
    color={colorChoice(subject)}
    close={(chose) => {
      menu = null;
      if (!chose) deck.terminals.focus();
    }}
  />
{/if}

<style>
  .head {
    display: flex;
    gap: 3px;
    padding: 8px 6px;
  }

  .head button {
    padding: 4px 6px;
    border: 1px solid #333a45;
    border-radius: 4px;
    background: #1d222a;
    color: inherit;
    font: inherit;
    font-size: 12px;
    white-space: nowrap;
  }

  .head .icon {
    flex: none;
    padding: 4px 5px;
  }

  .head button:hover {
    background: #2b323d;
  }

  .head .new-tab {
    flex: 1;
    min-width: 0;
  }

  .urgent-jump {
    margin: 0 6px 6px;
    padding: 4px 8px;
    border: 1px solid #6b5324;
    border-radius: 4px;
    background: #2f2614;
    color: #ffd37a;
    font: inherit;
    font-size: 11px;
    font-weight: 600;
    text-align: center;
  }

  .urgent-jump:hover {
    background: #3d3119;
  }

  .error {
    margin: 0 8px 8px;
    color: #ff8d9b;
    font-size: 12px;
    overflow-wrap: anywhere;
  }

  .groups {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 6px;
    min-height: 0;
    overflow-y: auto;
    padding: 0 6px;
  }

  /* An insert mark is a line drawn above the element. */
  .insert-before {
    box-shadow: 0 -2px 0 #5aa9ff;
  }

  .insert-end {
    box-shadow: 0 2px 0 #5aa9ff;
  }

  .dragging {
    opacity: 0.45;
  }

  .end {
    flex: 1 0 12px;
  }

  .end.insert-before {
    box-shadow: inset 0 2px 0 #5aa9ff;
  }

  .header {
    display: flex;
    align-items: center;
    border-radius: 4px;
    color: var(--group-color, #8b95a3);
  }

  .header.colored {
    background: color-mix(in srgb, var(--group-color) 12%, transparent);
  }

  .holds-active {
    outline: 1px solid #4a5361;
  }

  .drop-into {
    outline: 1px solid #5aa9ff;
  }

  .toggle {
    display: flex;
    flex: 1;
    gap: 6px;
    align-items: center;
    min-width: 0;
    padding: 4px 6px;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    font-size: 12px;
    font-weight: 700;
    text-align: left;
  }

  .name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .count {
    padding: 0 5px;
    border-radius: 8px;
    background: #2b323d;
    color: #d8dee6;
    font-size: 11px;
  }

  .branch {
    max-width: 72px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    padding: 0 5px;
    border-radius: 8px;
    background: #232a34;
    color: #8b95a3;
    font-size: 10px;
    font-weight: 500;
  }

  .action {
    width: 24px;
    padding: 0;
    border: 0;
    border-radius: 3px;
    background: none;
    color: #8b95a3;
    opacity: 0;
  }

  .header:hover .action,
  .action:focus-visible {
    opacity: 1;
  }

  .header :global(input) {
    margin: 2px 4px;
    font-size: 12px;
  }

  .tabs {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-height: 4px;
    padding-top: 2px;
  }
</style>
