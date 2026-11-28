<script lang="ts">
  // Compact top bar for agent tabs: agent, live model, effort, context meter,
  // and a 1-click clear/new button when context fills up.
  import type { Deck } from '../deck.svelte.ts';
  import {
    clearCommand,
    contextLevel,
    contextPercent,
    DEFAULT_CLEAR_AT,
    DEFAULT_SNIPPETS,
    formatTokens,
    resolveHudModelEffort,
  } from '../hud.ts';
  import { AGENT_NAMES } from '../rail.ts';
  import AgentIcon from './AgentIcon.svelte';

  let { deck }: { deck: Deck } = $props();

  const tab = $derived(deck.rail.tabs.find((candidate) => candidate.id === deck.rail.activeTab) ?? null);
  const info = $derived(tab ? (deck.telemetry[tab.id] ?? null) : null);
  const resolved = $derived(
    tab
      ? resolveHudModelEffort({
          agent: tab.agent,
          tabModel: tab.model,
          tabEffort: tab.effort,
          liveModel: info?.model ?? null,
          liveEffort: info?.effort ?? null,
          defaultModel: deck.defaultModels[tab.agent] || null,
          defaultEffort: deck.defaultEfforts[tab.agent] || null,
        })
      : { model: null, effort: null },
  );
  const clearAt = $derived(deck.settings.clearAt ?? DEFAULT_CLEAR_AT);
  const hasContext = $derived(
    info?.contextUsed != null && info?.contextWindow != null && info.contextWindow > 0,
  );
  const percent = $derived(
    hasContext ? contextPercent(info!.contextUsed!, info!.contextWindow!) : 0,
  );
  const level = $derived(contextLevel(percent, clearAt));
  const command = $derived(tab ? clearCommand(tab.agent) : null);
  const snippets = $derived(deck.settings.snippets ?? DEFAULT_SNIPPETS);
  const canClear = $derived(tab !== null && command !== null && deck.running(tab.id));
</script>

{#if tab && tab.agent !== 'shell'}
  <div class="hud" role="region" aria-label="Session status">
    <div class="identity">
      <AgentIcon agent={tab.agent} />
      <span class="agent">{AGENT_NAMES[tab.agent]}</span>
      {#if resolved.model}
        <span class="sep">·</span>
        <span class="model" title={resolved.model}>{resolved.model}</span>
      {/if}
      {#if resolved.effort}
        <span class="sep">·</span>
        <span class="effort">Effort: {resolved.effort}</span>
      {/if}
    </div>

    <div class="context">
      {#if hasContext}
        <span class="meter" aria-hidden="true">
          <span class="fill {level}" style:width="{percent}%"></span>
        </span>
        <span class="tokens {level}">
          {formatTokens(info!.contextUsed!)} / {formatTokens(info!.contextWindow!)} ({percent}%)
        </span>
        {#if level === 'clear'}
          <span class="cue" role="status">Clear recommended</span>
        {/if}
      {/if}
      {#each snippets as snippet (snippet.label)}
        <button
          type="button"
          class="clear"
          disabled={!canClear}
          title={`Send ${snippet.command} to this terminal`}
          onclick={() => deck.sendCommand(tab.id, snippet.command)}
        >
          {snippet.label}
        </button>
      {/each}
      {#if command}
        <button
          type="button"
          class="clear"
          class:alert={hasContext && level === 'clear'}
          disabled={!canClear}
          title={`Send ${command} to this terminal`}
          onclick={() => deck.clearTab(tab.id)}
        >
          {command}
        </button>
      {/if}
    </div>
  </div>
{/if}

<style>
  .hud {
    display: flex;
    gap: 12px;
    align-items: center;
    justify-content: space-between;
    min-height: 28px;
    padding: 3px 10px;
    border-bottom: 1px solid #2a2f37;
    background: #161a20;
    color: #c9d1dc;
    font-size: 12px;
    user-select: none;
  }

  .identity,
  .context {
    display: flex;
    gap: 6px;
    align-items: center;
    min-width: 0;
  }

  .agent {
    font-weight: 600;
    white-space: nowrap;
  }

  .sep {
    color: #5b6574;
  }

  .model {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: #d8dee6;
  }

  .effort {
    color: #8b95a3;
    white-space: nowrap;
  }

  .meter {
    width: 64px;
    height: 6px;
    overflow: hidden;
    border-radius: 3px;
    background: #2b323d;
    flex-shrink: 0;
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

  .fill.clear {
    background: #ff6174;
  }

  .tokens {
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    color: #8b95a3;
  }

  .tokens.filling {
    color: #ffc247;
  }

  .tokens.clear {
    color: #ff8d9b;
    font-weight: 600;
  }

  .cue {
    padding: 1px 6px;
    border-radius: 999px;
    background: #4a2029;
    color: #ff9aa7;
    font-size: 11px;
    font-weight: 600;
    white-space: nowrap;
  }

  .clear {
    padding: 2px 7px;
    border: 1px solid #333a45;
    border-radius: 4px;
    background: #1d222a;
    color: #d8dee6;
    font: inherit;
    font-size: 11px;
    white-space: nowrap;
  }

  .clear:hover:enabled {
    background: #28303b;
  }

  .clear.alert:enabled {
    border-color: #c94a5a;
    background: #5a222d;
    color: #ffd7dc;
    font-weight: 600;
  }

  .clear:disabled {
    opacity: 0.45;
  }
</style>
