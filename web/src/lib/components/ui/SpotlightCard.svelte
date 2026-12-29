<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    class?: string;
    spotlightColor?: string;
    children: Snippet;
  }

  let {
    class: className = '',
    spotlightColor = 'oklch(100% 0 0 / 0.055)',
    children
  }: Props = $props();

  function handlePointerMove(e: PointerEvent) {
    const el = e.currentTarget as HTMLElement;
    const rect = el.getBoundingClientRect();
    el.style.setProperty('--mx', `${e.clientX - rect.left}px`);
    el.style.setProperty('--my', `${e.clientY - rect.top}px`);
  }
</script>

<div
  class="rb-spotlight-card {className}"
  style="--rb-spot-color: {spotlightColor};"
  onpointermove={handlePointerMove}
  role="presentation"
>
  {@render children()}
</div>

<style>
  .rb-spotlight-card {
    position: relative;
    overflow: hidden;
    isolation: isolate;
    background: var(--bg-surface);
    border: 1px solid var(--border-hair);
    border-radius: var(--radius-md);
    transition: border-color var(--dur-micro) ease, background-color var(--dur-micro) ease;
  }

  @media (hover: hover) {
    .rb-spotlight-card:hover {
      border-color: var(--border-strong);
      background: var(--surface-card-hover);
    }
  }

  @media (hover: hover) and (prefers-reduced-motion: no-preference) {
    .rb-spotlight-card::before {
      content: '';
      position: absolute;
      inset: 0;
      border-radius: inherit;
      pointer-events: none;
      z-index: 0;
      opacity: 0;
      background: radial-gradient(
        240px circle at var(--mx, 50%) var(--my, 50%),
        var(--rb-spot-color),
        transparent 72%
      );
      transition: opacity 220ms var(--ease-snappy);
    }

    .rb-spotlight-card:hover::before {
      opacity: 1;
    }

    .rb-spotlight-card > :global(*) {
      position: relative;
      z-index: 1;
    }
  }
</style>
