<script lang="ts">
  // A modal dialog. The browser keeps the keyboard inside it, and Escape
  // dismisses it.
  import type { Snippet } from 'svelte';

  let {
    title,
    wide = false,
    dismiss,
    children,
  }: { title: string; wide?: boolean; dismiss: () => void; children: Snippet } = $props();

  function modal(dialog: HTMLDialogElement) {
    dialog.showModal();
  }
</script>

<dialog
  class:wide
  {@attach modal}
  aria-label={title}
  oncancel={(event) => {
    // Removed by its owner rather than closed by the browser.
    event.preventDefault();
    dismiss();
  }}
>
  <h1>{title}</h1>
  {@render children()}
</dialog>

<style>
  dialog {
    width: min(380px, calc(100vw - 32px));
    padding: 16px;
    border: 1px solid #333a45;
    border-radius: 8px;
    background: #1d222a;
    color: inherit;
    box-shadow: 0 12px 40px rgb(0 0 0 / 55%);
  }

  dialog.wide {
    width: min(460px, calc(100vw - 32px));
  }

  dialog::backdrop {
    background: rgb(0 0 0 / 50%);
  }

  h1 {
    margin: 0 0 8px;
    font-size: 15px;
    overflow-wrap: anywhere;
  }

  dialog :global(p) {
    margin: 0 0 16px;
    overflow-wrap: anywhere;
  }

  dialog :global(.buttons) {
    display: flex;
    gap: 8px;
    justify-content: flex-end;
  }

  dialog :global(button) {
    padding: 5px 12px;
    border: 1px solid #333a45;
    border-radius: 4px;
    background: #2b323d;
    color: inherit;
    font: inherit;
  }

  dialog :global(button.danger) {
    border-color: #a53947;
    background: #6d2630;
  }
</style>
