<script lang="ts">
  import type { StatusKind } from '../types.ts';

  let { status }: { status: StatusKind } = $props();

  // A shape as well as a colour, so the marks differ without the colour.
  const MARKS: Record<StatusKind, { label: string; glyph: string }> = {
    starting: { label: 'starting', glyph: '' },
    running: { label: 'running', glyph: '' },
    waiting: { label: 'waiting for you', glyph: '!' },
    finished: { label: 'finished', glyph: '✓' },
    ended: { label: 'ended', glyph: '' },
    sleeping: { label: 'sleeping', glyph: 'z' },
    failed: { label: 'failed', glyph: '✕' },
  };
</script>

<span
  class="mark {status}"
  data-status={status}
  role="img"
  aria-label={MARKS[status].label}
  title={MARKS[status].label}>{MARKS[status].glyph}</span
>

<style>
  .mark {
    display: inline-grid;
    flex: none;
    place-items: center;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    font-size: 10px;
    font-weight: 700;
    line-height: 1;
    color: #0f1216;
  }

  .starting {
    box-sizing: border-box;
    border: 2px solid #8b95a3;
    animation: pulse 1.4s ease-in-out infinite;
  }

  .running {
    width: 8px;
    height: 8px;
    margin: 3px;
    background: #5aa9ff;
    animation: pulse 1.4s ease-in-out infinite;
  }

  .waiting {
    background: #ffc247;
  }

  .finished {
    background: #4fd18b;
  }

  .ended {
    width: 8px;
    height: 8px;
    margin: 3px;
    border-radius: 1px;
    background: #6b7482;
  }

  .sleeping {
    background: #3b4454;
    color: #b5c0d0;
  }

  .failed {
    background: #ff6174;
  }

  @keyframes pulse {
    50% {
      opacity: 0.35;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .mark {
      animation: none;
    }
  }
</style>
