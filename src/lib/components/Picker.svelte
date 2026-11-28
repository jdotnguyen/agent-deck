<script lang="ts">
  // The new-tab picker: which agent, where, with which model, effort and
  // conversation, or one of the repo's project actions. Enter starts the tab
  // with the choices as they are (specs/new-tab-launcher).
  import { onMount, tick, untrack } from 'svelte';
  import * as backend from '../backend.ts';
  import type { Deck } from '../deck.svelte.ts';
  import { AGENT_NAMES, folderKey, repoName } from '../rail.ts';
  import type {
    Advice,
    Agent,
    AgentOptions,
    Conversation,
    Limit,
    ProjectAction,
  } from '../types.ts';
  import { ago, liveUsed, resetText } from '../usage.ts';
  import AgentIcon from './AgentIcon.svelte';
  import Dialog from './Dialog.svelte';

  let {
    deck,
    from,
    group,
  }: { deck: Deck; from: string | null; group: string | null } = $props();

  const AGENTS: Agent[] = ['claude', 'codex', 'antigravity'];

  /** A reply, with the choices it answers. */
  interface Reply<T> {
    key: string;
    value: T;
  }

  const seconds = () => Math.floor(Date.now() / 1000);

  let options = $state.raw<AgentOptions[]>([]);
  /** Folders to list besides recent projects: where it opened, and any browsed to. */
  let others = $state.raw<string[]>(untrack(() => (from === null ? [] : [from])));
  let folder = $state(untrack(() => from ?? ''));
  let targetGroup = $state(untrack(() => group ?? ''));
  /** The agent the user picked; until then `preset` is chosen. */
  let chosen = $state<Agent | null>(null);
  /** The suggestion as the picker opened, so that the choice never moves. */
  let preset = $state<Agent | null>(null);
  let suggested = $state<Agent | null>(null);
  /** Each agent's model and effort; empty leaves the choice to the CLI. */
  let picks = $state<Record<string, { model: string; effort: string }>>(
    Object.fromEntries(AGENTS.map((agent) => [agent, { model: '', effort: '' }])),
  );
  /** The agent and folder whose last conversation is to be resumed. */
  let resumeFor = $state<string | null>(null);
  let conversation = $state.raw<Reply<Conversation | null> | null>(null);
  let advice = $state.raw<Reply<Advice> | null>(null);
  let actions = $state.raw<Reply<ProjectAction[] | string> | null>(null);
  let problem = $state<string | null>(null);
  let ready = $state(false);
  let now = $state(seconds());

  let form: HTMLFormElement;
  /** Gone from the page, so that a late reply starts nothing. */
  let closed = false;
  let starting = false;

  const agent = $derived(chosen ?? preset);
  const option = $derived(options.find((candidate) => candidate.agent === agent));
  const installed = (agent: Agent) =>
    options.find((candidate) => candidate.agent === agent)?.installed;
  const pick = $derived(picks[agent ?? 'claude']);
  const efforts = $derived.by(() => {
    if (!option) return [];
    if (pick.model === '') return option.models.defaultEfforts;
    return option.models.models.find((model) => model.id === pick.model)?.efforts ?? [];
  });

  const folders = $derived.by(() => {
    const paths: string[] = [];
    const seen = new Set<string>();
    const add = (path: string) => {
      const trimmed = path.trim();
      if (!trimmed) return;
      const key = folderKey(trimmed);
      if (seen.has(key)) return;
      seen.add(key);
      paths.push(trimmed);
    };
    for (const path of deck.rail.recentFolders) add(path);
    for (const path of others) add(path);

    const counts = new Map<string, number>();
    for (const path of paths) {
      const name = repoName(path).toLowerCase();
      counts.set(name, (counts.get(name) ?? 0) + 1);
    }
    return paths.map((path) => {
      const name = repoName(path);
      return {
        path,
        label: (counts.get(name.toLowerCase()) ?? 0) > 1 ? `${name} — ${path}` : name,
      };
    });
  });

  const adviceKey = $derived(JSON.stringify([agent, pick.model]));
  const sessionKey = $derived(JSON.stringify([agent, folder]));
  const low = $derived(advice?.key === adviceKey ? advice.value.low : []);
  const alternative = $derived(
    advice?.key === adviceKey ? advice.value.alternative : null,
  );
  const earlier = $derived(conversation?.key === sessionKey ? conversation.value : null);
  const resuming = $derived(earlier !== null && resumeFor === sessionKey);
  const repoActions = $derived(actions?.key === folder ? actions.value : []);
  const canStart = $derived(!ready || (folder !== '' && agent !== null && !!option?.installed));

  /** A failed call leaves its part of the picker empty, and says why. */
  async function ask<T>(what: string, call: Promise<T>, otherwise: T): Promise<T> {
    try {
      return await call;
    } catch (error) {
      problem = `Could not ${what}: ${String(error)}`;
      return otherwise;
    }
  }

  function applyGroupDefaults(groupId: string, available: AgentOptions[]) {
    const chosenGroup = deck.rail.groups.find((candidate) => candidate.id === groupId);
    const preferred = chosenGroup?.defaultAgent;
    if (!preferred || preferred === 'shell') return;
    if (!available.find((candidate) => candidate.agent === preferred)?.installed) return;
    chosen = preferred;
    picks[preferred] = {
      model: chosenGroup.defaultModel ?? '',
      effort: chosenGroup.defaultEffort ?? '',
    };
  }

  async function load() {
    backend.usagePickerOpened().catch((error: unknown) => console.warn(error));
    // The listed spelling of the folder, so that the list shows it as chosen.
    folder =
      folders.find((candidate) => folderKey(candidate.path) === folderKey(folder))?.path ??
      (folder || (folders[0]?.path ?? ''));
    const agents = await ask('read the agents', backend.agentOptions(), []);
    options = agents;
    const first = agents.find((candidate) => candidate.installed)?.agent ?? null;
    const best =
      first === null
        ? null
        : (await ask('read the usage limits', backend.usageAdvice(first, null), null))?.best;
    suggested = best ?? null;
    preset = best ?? first;
    if (targetGroup !== '') applyGroupDefaults(targetGroup, agents);
    ready = true;
  }

  const loaded = load();

  onMount(() => {
    void loaded.then(async () => {
      await tick();
      // Enter and the arrows then act on the chosen agent.
      const at = document.activeElement;
      if (!closed && at instanceof HTMLInputElement && at.name === 'agent') {
        form.querySelector<HTMLInputElement>('input[name="agent"]:checked')?.focus();
      }
    });
    const timer = setInterval(() => (now = seconds()), 15_000);
    return () => {
      closed = true;
      clearInterval(timer);
    };
  });

  // New limits change the suggestion, and bring Antigravity's models.
  let seen = untrack(() => deck.usage);
  $effect(() => {
    if (!ready || deck.usage === seen) return;
    seen = deck.usage;
    now = seconds();
    void ask('read the agents', backend.agentOptions(), options).then(
      (agents) => (options = agents),
    );
  });

  $effect(() => {
    void deck.usage;
    const key = adviceKey;
    if (!ready || agent === null) return;
    void ask('read the usage limits', backend.usageAdvice(agent, pick.model || null), null).then(
      (value) => {
        if (!value || key !== adviceKey) return;
        advice = { key, value };
        suggested = value.best;
      },
    );
  });

  $effect(() => {
    const key = sessionKey;
    if (!ready || agent === null || folder === '') return;
    void ask('look for a conversation', backend.lastConversation(agent, folder), null).then(
      (value) => {
        if (key === sessionKey) conversation = { key, value };
      },
    );
  });

  $effect(() => {
    const key = folder;
    if (!ready || key === '') return;
    backend.projectActions(key).then(
      (value) => {
        if (key === folder) actions = { key, value };
      },
      (error: unknown) => {
        if (key === folder) actions = { key, value: String(error) };
      },
    );
  });

  function pickGroup() {
    const chosenGroup = deck.rail.groups.find((candidate) => candidate.id === targetGroup);
    if (targetGroup !== '') applyGroupDefaults(targetGroup, options);
    const path = chosenGroup?.repo;
    if (!path) return;
    const listed = folders.find((candidate) => folderKey(candidate.path) === folderKey(path));
    if (!listed) others = [...others, path];
    folder = listed?.path ?? path;
  }

  function pickModel() {
    // A new model may not take the old effort.
    if (!efforts.includes(pick.effort)) pick.effort = '';
  }

  /**
   * Starts the tab as chosen. A choice that is nearly used up starts only once
   * its warning has been on screen.
   */
  async function start() {
    if (starting) return;
    starting = true;
    try {
      const warned = low.length > 0;
      await loaded;
      if (closed || agent === null || folder === '' || !option?.installed) return;
      const choice = {
        agent,
        folder,
        group: targetGroup || null,
        model: pick.model || null,
        effort: pick.effort || null,
      };
      const key = adviceKey;
      if (advice?.key !== key) {
        const value = await ask(
          'read the usage limits',
          backend.usageAdvice(choice.agent, choice.model),
          null,
        );
        // Changed while waiting, so Enter was meant for something else.
        if (closed || key !== adviceKey || choice.folder !== folder) return;
        if (value) advice = { key, value };
      }
      if (!warned && low.length > 0) return;
      deck.openTab(choice, resuming ? (earlier?.id ?? null) : null);
    } finally {
      starting = false;
    }
  }

  function runAction({ name, run }: ProjectAction) {
    deck.openTab({
      agent: 'shell',
      folder,
      group: targetGroup || null,
      title: name,
      command: run,
    });
  }

  async function browse() {
    const path = await ask('browse for a folder', backend.browseFolder(folder), null);
    if (closed || path === null) return;
    const listed = folders.find((candidate) => folderKey(candidate.path) === folderKey(path));
    if (!listed) others = [...others, path];
    folder = listed?.path ?? path;
  }

  /** Enter starts the tab from any field. On a button it presses the button. */
  function keys(event: KeyboardEvent) {
    if (event.key !== 'Enter' || event.target instanceof HTMLButtonElement) return;
    event.preventDefault();
    // Held down since it opened the picker, it starts nothing.
    if (!event.repeat) void start();
  }

  const limitName = (limit: Limit) =>
    limit.group ? `${limit.group} · ${limit.label}` : limit.label;
</script>

<Dialog title="New tab" wide dismiss={() => deck.closePicker()}>
  <!-- The keys of every field in the form. -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <form
    bind:this={form}
    onkeydown={keys}
    onsubmit={(event) => {
      event.preventDefault();
      void start();
    }}
  >
    <fieldset class="agents">
      <legend>Agent</legend>
      {#each AGENTS as name (name)}
        {@const missing = installed(name) === false}
        <label class="agent" class:missing>
          <input
            type="radio"
            name="agent"
            value={name}
            checked={agent === name}
            disabled={missing}
            onchange={() => (chosen = name)}
          />
          <AgentIcon agent={name} />
          <span class="name">{AGENT_NAMES[name]}</span>
          {#if missing}
            <span class="note">not installed</span>
          {:else if suggested === name}
            <span class="note suggestion" title="The most room left on its limits">suggested</span>
          {/if}
        </label>
      {/each}
    </fieldset>

    <div class="field">
      <label for="picker-folder">Project</label>
      <select id="picker-folder" bind:value={folder} title={folder}>
        {#if folders.length === 0}
          <option value="" disabled>No recent projects — use Browse…</option>
        {:else}
          {#each folders as candidate (candidate.path)}
            <option value={candidate.path}>{candidate.label}</option>
          {/each}
        {/if}
      </select>
      <button type="button" onclick={browse}>Browse…</button>
    </div>

    <div class="field">
      <label for="picker-group">Group</label>
      <select id="picker-group" bind:value={targetGroup} onchange={pickGroup}>
        <option value="">Auto (by repo)</option>
        {#each deck.rail.groups as candidate (candidate.id)}
          <option value={candidate.id}>{candidate.name}</option>
        {/each}
      </select>
    </div>

    <div class="field">
      <label for="picker-model">Model</label>
      <select id="picker-model" bind:value={pick.model} onchange={pickModel}>
        <option value="">
          CLI's default{option?.models.defaultModel ? ` (${option.models.defaultModel})` : ''}
        </option>
        {#each option?.models.models ?? [] as model (model.id)}
          <option value={model.id}>{model.name}</option>
        {/each}
      </select>
    </div>

    <!-- Antigravity's model names include the effort. -->
    {#if agent !== 'antigravity'}
      <div class="field">
        <label for="picker-effort">Effort</label>
        <select id="picker-effort" bind:value={pick.effort}>
          <option value="">CLI's default</option>
          {#each efforts as effort (effort)}
            <option value={effort}>{effort}</option>
          {/each}
        </select>
      </div>
    {/if}

    <fieldset class="session">
      <legend>Session</legend>
      <label>
        <input
          type="radio"
          name="session"
          checked={!resuming}
          onchange={() => (resumeFor = null)}
        />
        New conversation
      </label>
      {#if earlier}
        <label>
          <input
            type="radio"
            name="session"
            checked={resuming}
            onchange={() => (resumeFor = sessionKey)}
          />
          Resume last conversation
          <span class="note">
            {earlier.lastUsed > 0 ? `used ${ago(earlier.lastUsed, now)}` : 'last use unknown'}
          </span>
        </label>
      {/if}
    </fieldset>

    {#if low.length > 0 && agent !== null}
      <div class="warning" role="alert">
        <strong>{AGENT_NAMES[agent]} is nearly used up.</strong>
        <ul>
          {#each low as limit, index (index)}
            {@const reset = resetText(limit, now)}
            <li>
              {limitName(limit)}: {Math.round(liveUsed(limit, now))}% used{reset ? `, ${reset}` : ''}
            </li>
          {/each}
        </ul>
        {#if alternative !== null}
          <div class="other">
            <span>{AGENT_NAMES[alternative]} has room.</span>
            <button type="button" onclick={() => (chosen = alternative)}>
              Use {AGENT_NAMES[alternative]}
            </button>
          </div>
        {/if}
      </div>
    {/if}

    {#if typeof repoActions === 'string'}
      <p class="problem" role="alert">Could not read the project actions: {repoActions}</p>
    {:else if repoActions.length > 0}
      <fieldset class="actions">
        <legend>Project actions</legend>
        {#each repoActions as action, index (index)}
          <button type="button" title={action.run} onclick={() => runAction(action)}>
            {action.name}
          </button>
        {/each}
      </fieldset>
    {/if}

    {#if problem}
      <p class="problem" role="alert">{problem}</p>
    {/if}

    <div class="buttons">
      <button type="button" onclick={() => deck.closePicker()}>Cancel</button>
      <button type="submit" class="primary" disabled={!canStart}>
        {low.length > 0 ? 'Start anyway' : 'Start'}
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

  fieldset {
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }

  legend,
  .field > label {
    color: #8b95a3;
  }

  legend {
    margin-bottom: 4px;
    padding: 0;
  }

  .agent,
  .session label {
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 3px 0;
  }

  input {
    margin: 0;
  }

  .name {
    flex: 1;
  }

  .missing {
    opacity: 0.5;
  }

  .note {
    color: #8b95a3;
    font-size: 12px;
  }

  .suggestion {
    color: #6fd58c;
  }

  .field {
    display: flex;
    gap: 8px;
    align-items: center;
  }

  .field > label {
    width: 48px;
  }

  select {
    flex: 1;
    min-width: 0;
    padding: 4px;
    border: 1px solid #333a45;
    border-radius: 4px;
    background: #161a20;
    color: inherit;
    font: inherit;
  }

  .warning {
    padding: 8px 10px;
    border: 1px solid #a53947;
    border-radius: 4px;
    background: #3a1c22;
  }

  ul {
    margin: 4px 0;
    padding-left: 18px;
  }

  .other {
    display: flex;
    gap: 8px;
    align-items: center;
    justify-content: space-between;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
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

  button:disabled {
    opacity: 0.5;
  }
</style>
