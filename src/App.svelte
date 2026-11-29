<script lang="ts">
  import { onMount } from 'svelte';
  import CommandPalette from './lib/components/CommandPalette.svelte';
  import Dialog from './lib/components/Dialog.svelte';
  import Picker from './lib/components/Picker.svelte';
  import Rail from './lib/components/Rail.svelte';
  import SettingsDialog from './lib/components/SettingsDialog.svelte';
  import StatusMark from './lib/components/StatusMark.svelte';
  import TerminalPane from './lib/components/TerminalPane.svelte';
  import UsageStrip from './lib/components/UsageStrip.svelte';
  import { Deck } from './lib/deck.svelte.ts';
  import { sendDroppedFiles } from './lib/dropped.ts';
  import { mostUrgent } from './lib/rail.ts';

  const deck = new Deck();

  let railHidden = $state(false);
  let paletteOpen = $state(false);
  let settingsOpen = $state(false);
  let searchOpen = $state(false);
  const urgent = $derived(mostUrgent(deck.rail.tabs.map((tab) => deck.status(tab.id).kind)));

  onMount(() => deck.boot());

  /** The app's own shortcuts, taken before the terminal sees the keys. */
  function shortcut(event: KeyboardEvent) {
    if (!event.ctrlKey || event.altKey || event.metaKey) return;
    // A dialog has the keyboard to itself.
    if (deck.question || deck.picker || paletteOpen || settingsOpen) return;
    const key = event.key.toLowerCase();
    let action: () => void;
    if (key === 'tab') action = () => deck.cycle(event.shiftKey ? -1 : 1);
    else if (!event.shiftKey && key === 'k') action = () => (paletteOpen = true);
    else if (!event.shiftKey && key === ',') action = () => (settingsOpen = true);
    else if (!event.shiftKey && key === 'f') {
      action = () => {
        if (deck.rail.activeTab !== null) searchOpen = true;
      };
    } else if (!event.shiftKey && (key === '=' || key === '+')) action = () => deck.zoom(1);
    else if (!event.shiftKey && key === '-') action = () => deck.zoom(-1);
    else if (!event.shiftKey && key === '0') action = () => deck.zoom(0);
    else if (event.shiftKey && key === 't') action = () => deck.openPicker();
    else if (event.shiftKey && key === 'u') action = () => deck.jumpUrgent();
    else if (event.shiftKey && key === 'd') {
      action = () => {
        if (deck.rail.activeTab !== null) deck.duplicateTab(deck.rail.activeTab);
      };
    } else if (event.shiftKey && key === 'w') {
      action = () => {
        if (deck.rail.activeTab !== null) deck.requestClose(deck.rail.activeTab);
      };
    } else return;
    event.preventDefault();
    event.stopPropagation();
    // Held down, it moves on through the tabs but opens and closes only once.
    if (!event.repeat || key === 'tab') action();
  }

  /**
   * The tab whose terminal a file is being dragged over, if it can take one:
   * the visible tab, with the pointer over the terminal pane.
   */
  function dropTarget(event: DragEvent): string | null {
    if (!(event.target instanceof Element) || !event.target.closest('.stage')) return null;
    if (deck.question || deck.picker || paletteOpen || settingsOpen) return null;
    return deck.rail.activeTab;
  }

  /**
   * Files dropped on the terminal have their paths typed in. Anywhere else, a
   * dropped file would replace the app with it, so it is refused.
   */
  function files(event: DragEvent) {
    const transfer = event.dataTransfer;
    if (!transfer?.types.includes('Files')) return;
    event.preventDefault();
    const tab = dropTarget(event);
    if (event.type === 'drop') {
      if (tab !== null) sendDroppedFiles(tab, transfer.files);
    } else {
      transfer.dropEffect = tab === null ? 'none' : 'copy';
    }
  }
</script>

<svelte:window
  onkeydowncapture={shortcut}
  ondragover={files}
  ondrop={files}
  onfocus={() => void deck.refreshBranches()}
/>

<div class="app" class:narrow={railHidden}>
  <nav class="rail" aria-label="Tabs">
    {#if railHidden}
      <button
        type="button"
        class="show"
        aria-label="Show the tab rail"
        title="Show the tab rail"
        onclick={() => {
          railHidden = false;
          deck.terminals.focus();
        }}>»</button
      >
      {#if urgent}<StatusMark status={urgent} />{/if}
    {:else}
      <Rail
        {deck}
        hide={() => {
          railHidden = true;
          deck.terminals.focus();
        }}
        openSettings={() => (settingsOpen = true)}
      />
      <UsageStrip {deck} />
    {/if}
  </nav>
  <main class="stage">
    <TerminalPane
      {deck}
      {searchOpen}
      closeSearch={() => {
        searchOpen = false;
        deck.terminals.focus();
      }}
    />
  </main>
</div>

{#if deck.question}
  {@const question = deck.question}
  <Dialog title={question.title} dismiss={() => deck.answer(false)}>
    <p>{question.message}</p>
    <div class="buttons">
      <!-- First, so that it has the focus: Enter keeps the tab. -->
      <button type="button" onclick={() => deck.answer(false)}>Cancel</button>
      <button type="button" class="danger" onclick={() => deck.answer(true)}
        >{question.action}</button
      >
    </div>
  </Dialog>
{/if}

{#if deck.picker}
  <Picker {deck} from={deck.picker.folder} group={deck.picker.group} />
{/if}

{#if paletteOpen}
  <CommandPalette
    {deck}
    toggleRail={() => {
      railHidden = !railHidden;
      deck.terminals.focus();
    }}
    openSettings={() => (settingsOpen = true)}
    close={() => {
      paletteOpen = false;
      deck.terminals.focus();
    }}
  />
{/if}

{#if settingsOpen}
  <SettingsDialog
    {deck}
    close={() => {
      settingsOpen = false;
      deck.terminals.focus();
    }}
  />
{/if}

<style>
  .app {
    display: grid;
    grid-template-columns: 240px 1fr;
    grid-template-rows: 100%;
    height: 100%;
  }

  .app.narrow {
    grid-template-columns: 36px 1fr;
  }

  .rail {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    border-right: 1px solid #2a2f37;
    background: #161a20;
    font-size: 13px;
    user-select: none;
  }

  .narrow .rail {
    gap: 10px;
    align-items: center;
    padding-top: 8px;
  }

  .show {
    width: 26px;
    padding: 4px 0;
    border: 1px solid #333a45;
    border-radius: 4px;
    background: #1d222a;
    color: inherit;
  }

  .stage {
    min-width: 0;
    min-height: 0;
  }
</style>
