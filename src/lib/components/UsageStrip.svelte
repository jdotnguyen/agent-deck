<script lang="ts">
  // Each installed agent's five-hour and weekly use at the bottom of the rail,
  // with everything else on hover or focus.
  import type { Deck } from '../deck.svelte.ts';
  import { AGENT_NAMES } from '../rail.ts';
  import type { AgentView, Limit } from '../types.ts';
  import { ago, headline, isStale, level, liveUsed, resetText } from '../usage.ts';
  import AgentIcon from './AgentIcon.svelte';

  let { deck }: { deck: Deck } = $props();

  const TICK = 15_000;
  const seconds = () => Math.floor(Date.now() / 1000);

  let now = $state(seconds());
  let hovered = $state(false);
  let focused = $state(false);
  const open = $derived(hovered || focused);
  const agents = $derived(deck.usage.filter((view) => view.installed));

  $effect(() => {
    const timer = setInterval(() => (now = seconds()), TICK);
    return () => clearInterval(timer);
  });

  // New limits are read against the present, not the last tick.
  $effect(() => {
    void deck.usage;
    now = seconds();
  });

  function windows(view: AgentView): { short: string; name: string; limit: Limit | undefined }[] {
    const { fiveHour, week } = headline(view, deck.defaultModels[view.agent] ?? '');
    return [
      { short: '5h', name: '5 hour', limit: fiveHour },
      { short: 'wk', name: 'Week', limit: week },
    ];
  }

  const percent = (limit: Limit) => Math.round(liveUsed(limit, now));
</script>

{#if agents.length > 0}
  <!-- Focusable, so the details are there from the keyboard too. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div
    class="strip"
    role="group"
    aria-label="Usage limits"
    tabindex="0"
    onmouseenter={() => (hovered = true)}
    onmouseleave={() => (hovered = false)}
    onfocus={() => (focused = true)}
    onblur={() => (focused = false)}
  >
    {#each agents as view (view.agent)}
      {@const stale = isStale(view, now)}
      <div class="row" class:stale data-agent={view.agent}>
        <AgentIcon agent={view.agent} />
        {#if view.usage}
          {#each windows(view) as { short, name, limit } (short)}
            <span class="window">
              <span class="short">{short}</span>
              {#if limit}
                <span
                  class="bar"
                  role="meter"
                  aria-label="{AGENT_NAMES[view.agent]} {name} use"
                  aria-valuemin="0"
                  aria-valuemax="100"
                  aria-valuenow={percent(limit)}
                >
                  <span
                    class="fill {level(liveUsed(limit, now), deck.settings.lowQuota)}"
                    style:width="{Math.min(100, liveUsed(limit, now))}%"
                  ></span>
                </span>
                <span class="percent">{percent(limit)}%</span>
              {:else}
                <span class="unknown">–</span>
              {/if}
            </span>
          {/each}
          {#if stale}
            <span class="age">{ago(view.usage.fetched, now)}</span>
          {/if}
        {:else}
          <span class="unknown">{view.error ? 'unavailable' : 'reading limits…'}</span>
        {/if}
      </div>
    {/each}

    {#if open}
      <div class="details" role="tooltip">
        {#each agents as view (view.agent)}
          <section aria-label={AGENT_NAMES[view.agent]}>
            <h2>{AGENT_NAMES[view.agent]}</h2>
            {#if view.usage}
              <table>
                <tbody>
                  <!-- By position: nothing promises that labels differ. -->
                  {#each view.usage.limits as limit, index (index)}
                    <tr>
                      <th scope="row">{limit.group ? `${limit.group} · ` : ''}{limit.label}</th>
                      <td class="number">{percent(limit)}%</td>
                      <td>{resetText(limit, now)}</td>
                    </tr>
                  {/each}
                </tbody>
              </table>
              {#each view.usage.extra as line, index (index)}
                <p>{line}</p>
              {/each}
              <p>
                Fetched {ago(view.usage.fetched, now)}{view.fetching ? ', fetching again…' : ''}
              </p>
            {:else if !view.error}
              <p>Reading limits…</p>
            {/if}
            {#if view.error}
              <p class="error">{view.usage ? 'Last fetch failed' : 'Unavailable'}: {view.error}</p>
            {/if}
          </section>
        {/each}
      </div>
    {/if}
  </div>
{/if}

<style>
  .strip {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px;
    border-top: 1px solid #2a2f37;
    font-size: 11px;
    color: #8b95a3;
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
  }

  .window {
    display: flex;
    flex: 1;
    gap: 4px;
    align-items: center;
  }

  .bar {
    flex: 1;
    height: 6px;
    overflow: hidden;
    border-radius: 3px;
    background: #2b323d;
  }

  .fill {
    display: block;
    height: 100%;
  }

  .fill.ok {
    background: #4fd18b;
  }

  .fill.filling {
    background: #ffc247;
  }

  .fill.low {
    background: #ff6174;
  }

  .percent {
    width: 4ch;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .stale .window {
    opacity: 0.55;
  }

  .age {
    flex-basis: 100%;
    padding-left: 24px;
  }

  /* Over the terminal, beside the strip. */
  .details {
    position: fixed;
    bottom: 8px;
    left: 248px;
    z-index: 10;
    max-width: calc(100vw - 264px);
    max-height: calc(100vh - 16px);
    overflow: auto;
    padding: 4px 12px;
    border: 1px solid #333a45;
    border-radius: 6px;
    background: #1d222a;
    box-shadow: 0 8px 24px rgb(0 0 0 / 45%);
    color: #d8dee6;
    font-size: 12px;
  }

  /* No gap for the pointer to fall into on its way to the details. */
  .details::before {
    content: '';
    position: absolute;
    top: 0;
    bottom: 0;
    left: -12px;
    width: 12px;
  }

  h2 {
    margin: 8px 0 4px;
    font-size: 12px;
  }

  table {
    border-collapse: collapse;
  }

  th,
  td {
    padding: 1px 12px 1px 0;
    font-weight: 400;
    text-align: left;
    white-space: nowrap;
  }

  .number {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  p {
    margin: 4px 0;
    color: #8b95a3;
  }

  .error {
    color: #ff8d9b;
  }
</style>
