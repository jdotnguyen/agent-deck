<script lang="ts">
  import { AGENT_NAMES } from '../rail.ts';
  import type { Agent } from '../types.ts';

  let { agent }: { agent: Agent } = $props();

  const LETTERS: Record<Agent, string> = {
    claude: 'C',
    codex: 'X',
    antigravity: 'A',
    shell: '>',
  };
</script>

<span class="icon {agent}" role="img" aria-label={AGENT_NAMES[agent]} title={AGENT_NAMES[agent]}
  >{LETTERS[agent]}</span
>

<style>
  .icon {
    display: inline-grid;
    flex: none;
    place-items: center;
    width: 18px;
    height: 18px;
    border-radius: 4px;
    font-size: 11px;
    font-weight: 700;
    color: #0f1216;
  }

  /* The launcher's colours. */
  .claude {
    background: rgb(222 128 90);
  }

  .codex {
    background: rgb(40 200 160);
  }

  .antigravity {
    background: rgb(110 140 255);
  }

  .shell {
    background: #8b95a3;
  }
</style>
