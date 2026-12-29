<script lang="ts">
  interface Props {
    value: number;
    duration?: number;
    formatter: (n: number) => string;
    instant?: boolean;
  }

  let { value, duration = 420, formatter, instant = false }: Props = $props();

  let displayValue = $state(0);
  let lastTarget = 0;

  $effect(() => {
    const target = Number.isFinite(value) ? value : 0;
    const reduced =
      typeof window !== 'undefined' &&
      window.matchMedia('(prefers-reduced-motion: reduce)').matches;

    if (instant || reduced || duration <= 0 || typeof requestAnimationFrame === 'undefined') {
      displayValue = target;
      lastTarget = target;
      return;
    }

    const from = lastTarget;
    lastTarget = target;
    if (from === target) {
      displayValue = target;
      return;
    }

    let rafId = 0;
    const start = performance.now();

    function tick(now: number) {
      const elapsed = now - start;
      const t = Math.min(1, elapsed / duration);
      // Cubic ease-out matching --ease-snappy feel
      const eased = 1 - Math.pow(1 - t, 3);
      displayValue = from + (target - from) * eased;
      if (t < 1) {
        rafId = requestAnimationFrame(tick);
      } else {
        displayValue = target;
      }
    }

    rafId = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(rafId);
  });
</script>

<span class="rb-countup tnum">{formatter(displayValue)}</span>

<style>
  .rb-countup {
    font-variant-numeric: tabular-nums;
    font-feature-settings: 'tnum' 1;
  }
</style>
