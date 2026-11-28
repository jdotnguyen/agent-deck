<script lang="ts">
  import { untrack } from 'svelte';
  import type { Deck } from '../deck.svelte.ts';
  import { DEFAULT_CLEAR_AT, DEFAULT_SNIPPETS } from '../hud.ts';
  import type { Snippet } from '../types.ts';
  import Dialog from './Dialog.svelte';

  let { deck, close }: { deck: Deck; close: () => void } = $props();

  let clearAt = $state(untrack(() => deck.settings.clearAt ?? DEFAULT_CLEAR_AT));
  let lowQuota = $state(untrack(() => deck.settings.lowQuota));
  let scrollback = $state(untrack(() => deck.settings.scrollback));
  let fontSize = $state(untrack(() => deck.settings.fontSize ?? 14));
  let snippets = $state<Snippet[]>(
    untrack(() => (deck.settings.snippets ?? DEFAULT_SNIPPETS).map((s) => ({ ...s }))),
  );
  let saving = $state(false);
  let problem = $state<string | null>(null);

  function addSnippet() {
    snippets = [...snippets, { label: '', command: '' }];
  }

  function removeSnippet(index: number) {
    snippets = snippets.filter((_, i) => i !== index);
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (saving) return;
    saving = true;
    problem = null;
    try {
      const cleaned = snippets
        .map((s) => ({ label: s.label.trim(), command: s.command.trim() }))
        .filter((s) => s.label && s.command);
      await deck.updateSettings({
        scrollback: Math.max(500, Math.min(50_000, Math.round(Number(scrollback) || 5_000))),
        fontSize: Math.max(9, Math.min(28, Math.round(Number(fontSize) || 14))),
        lowQuota: Math.max(10, Math.min(100, Math.round(Number(lowQuota) || 90))),
        clearAt: Math.max(10, Math.min(100, Math.round(Number(clearAt) || DEFAULT_CLEAR_AT))),
        snippets: cleaned,
      });
      close();
    } catch (error) {
      problem = `Could not save settings: ${String(error)}`;
    } finally {
      saving = false;
    }
  }
</script>

<Dialog title="Settings" wide dismiss={close}>
  <form onsubmit={submit}>
    <div class="field">
      <label for="set-clear-at">Clear context cue (%)</label>
      <input id="set-clear-at" type="number" min="10" max="100" bind:value={clearAt} />
    </div>

    <div class="field">
      <label for="set-low-quota">Low quota warning (%)</label>
      <input id="set-low-quota" type="number" min="10" max="100" bind:value={lowQuota} />
    </div>

    <div class="field">
      <label for="set-scrollback">Terminal scrollback (lines)</label>
      <input
        id="set-scrollback"
        type="number"
        min="500"
        max="50000"
        step="500"
        bind:value={scrollback}
      />
    </div>

    <div class="field">
      <label for="set-font-size">Terminal font size (px)</label>
      <input id="set-font-size" type="number" min="9" max="28" bind:value={fontSize} />
    </div>

    <fieldset class="snippets">
      <legend>Quick-command snippets</legend>
      {#each snippets as snippet, index (index)}
        <div class="snippet-row">
          <input
            type="text"
            aria-label="Snippet label {index + 1}"
            placeholder="Label (e.g. /plan)"
            bind:value={snippet.label}
          />
          <input
            type="text"
            aria-label="Snippet command {index + 1}"
            placeholder="Command (e.g. /plan)"
            bind:value={snippet.command}
          />
          <button
            type="button"
            class="remove"
            aria-label="Remove snippet {index + 1}"
            onclick={() => removeSnippet(index)}>×</button
          >
        </div>
      {/each}
      <button type="button" class="add" onclick={addSnippet}>+ Add snippet</button>
    </fieldset>

    {#if problem}
      <p class="problem" role="alert">{problem}</p>
    {/if}

    <div class="buttons">
      <button type="button" onclick={close}>Cancel</button>
      <button type="submit" class="primary" disabled={saving}>
        {saving ? 'Saving…' : 'Save'}
      </button>
    </div>
  </form>
</Dialog>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 12px;
    font-size: 13px;
  }

  .field {
    display: flex;
    gap: 10px;
    align-items: center;
    justify-content: space-between;
  }

  .field label,
  legend {
    color: #8b95a3;
  }

  .field input {
    width: 110px;
  }

  input {
    padding: 5px 8px;
    border: 1px solid #333a45;
    border-radius: 4px;
    background: #161a20;
    color: inherit;
    font: inherit;
  }

  fieldset {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    border: 0;
  }

  legend {
    margin-bottom: 4px;
    padding: 0;
  }

  .snippet-row {
    display: flex;
    gap: 6px;
    align-items: center;
  }

  .snippet-row input {
    flex: 1;
    min-width: 0;
  }

  .remove {
    width: 26px;
    padding: 4px 0;
  }

  .add {
    align-self: flex-start;
  }

  .problem {
    margin: 0;
    color: #ff8d9b;
    font-size: 12px;
  }

  .primary:enabled {
    border-color: #2f6fb3;
    background: #1f4d80;
  }
</style>
