<script lang="ts" module>
  export interface MenuItem {
    label: string;
    run(): void;
  }
</script>

<script lang="ts">
  import { GROUP_COLORS, type GroupColor } from '../rail.ts';

  let {
    x,
    y,
    label,
    items,
    color,
    close,
  }: {
    x: number;
    y: number;
    label: string;
    items: MenuItem[];
    /** Offers the colours, with the present one chosen. */
    color?: { chosen: string | null; pick(color: GroupColor | null): void };
    /** `chose` is false when the menu was dismissed. */
    close: (chose: boolean) => void;
  } = $props();

  let menu: HTMLDivElement;
  let left = $state(0);
  let top = $state(0);

  // Kept inside the window.
  $effect(() => {
    left = Math.max(0, Math.min(x, window.innerWidth - menu.offsetWidth - 4));
    top = Math.max(0, Math.min(y, window.innerHeight - menu.offsetHeight - 4));
  });

  $effect(() => menu.querySelector('button')?.focus());

  function choose(run: () => void) {
    // Before closing: `items` and `color` are read from the menu being open.
    run();
    close(true);
  }

  function keys(event: KeyboardEvent) {
    const buttons = [...menu.querySelectorAll('button')];
    const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
    const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[event.key];
    if (event.key === 'Escape' || event.key === 'Tab') close(false);
    else if (step) buttons[(at + step + buttons.length) % buttons.length]?.focus();
    else return;
    event.preventDefault();
  }
</script>

<svelte:window
  onpointerdown={(event) => {
    if (!menu.contains(event.target as Node)) close(false);
  }}
  onblur={() => close(false)}
/>

<div
  bind:this={menu}
  class="menu"
  role="menu"
  tabindex="-1"
  aria-label={label}
  style:left="{left}px"
  style:top="{top}px"
  onkeydown={keys}
  oncontextmenu={(event) => event.preventDefault()}
>
  {#each items as item (item.label)}
    <button type="button" role="menuitem" onclick={() => choose(item.run)}>{item.label}</button>
  {/each}
  {#if color}
    <div class="colors" role="group" aria-label="Colour">
      {#each [null, ...GROUP_COLORS] as choice (choice)}
        <button
          type="button"
          role="menuitemradio"
          class="swatch"
          aria-checked={color.chosen === choice}
          aria-label={choice ?? 'no colour'}
          title={choice ?? 'no colour'}
          style:--swatch={choice ? `var(--group-${choice})` : 'transparent'}
          onclick={() => choose(() => color.pick(choice))}
        ></button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .menu {
    position: fixed;
    z-index: 20;
    display: flex;
    flex-direction: column;
    width: 172px;
    padding: 4px;
    border: 1px solid #333a45;
    border-radius: 6px;
    background: #1d222a;
    box-shadow: 0 8px 24px rgb(0 0 0 / 45%);
  }

  [role='menuitem'] {
    padding: 5px 8px;
    border: 0;
    border-radius: 4px;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
  }

  [role='menuitem']:hover,
  [role='menuitem']:focus-visible {
    background: #2b323d;
  }

  .colors {
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    gap: 6px;
    justify-items: center;
    padding: 6px 4px 4px;
    border-top: 1px solid #333a45;
    margin-top: 4px;
  }

  .swatch {
    width: 20px;
    height: 20px;
    padding: 0;
    border: 1px solid #4a5361;
    border-radius: 50%;
    background: var(--swatch);
  }

  .swatch[aria-checked='true'] {
    outline: 2px solid #d8dee6;
    outline-offset: 1px;
  }
</style>
