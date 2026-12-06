<script lang="ts">
  // Live area sparkline for Dashboard telemetry cards. Uses semantic CSS tokens
  // exclusively so light/dark themes and no-hardcoded-hex lint stay clean.
  let {
    samples = [],
    value = null,
    tone = 'cyan',
    uid = 'sp'
  }: {
    samples?: number[];
    value?: number | null;
    tone?: 'cyan' | 'violet' | 'emerald' | 'warn' | 'crit' | 'muted';
    uid?: string;
  } = $props();

  const W = 120;
  const H = 36;
  const PAD_Y = 3;

  const colorVar = $derived(
    tone === 'crit'
      ? 'var(--status-crit)'
      : tone === 'warn'
        ? 'var(--status-warn)'
        : tone === 'muted'
          ? 'var(--text-faint)'
          : tone === 'violet'
            ? 'var(--chart-violet)'
            : tone === 'emerald'
              ? 'var(--chart-emerald)'
              : 'var(--chart-cyan)'
  );

  const points = $derived.by(() => {
    const raw =
      samples.length >= 2
        ? samples
        : value != null
          ? [value, value]
          : [0, 0];
    const n = raw.length;
    return raw.map((v, i) => {
      const clamped = Math.max(0, Math.min(100, v));
      const x = n === 1 ? W : (i / (n - 1)) * W;
      const y = H - PAD_Y - (clamped / 100) * (H - PAD_Y * 2);
      return [Number(x.toFixed(1)), Number(y.toFixed(1))] as const;
    });
  });

  const linePath = $derived(
    points.map(([x, y], i) => `${i === 0 ? 'M' : 'L'}${x},${y}`).join(' ')
  );

  const areaPath = $derived(`${linePath} L${W},${H} L0,${H} Z`);
  const gradId = $derived(`spark-${uid.replace(/[^a-zA-Z0-9_-]/g, '')}`);
</script>

<svg
  viewBox="0 0 {W} {H}"
  preserveAspectRatio="none"
  class="block h-9 w-full overflow-visible"
  aria-hidden="true"
>
  <defs>
    <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color={colorVar} stop-opacity="0.48" />
      <stop offset="85%" stop-color={colorVar} stop-opacity="0.06" />
      <stop offset="100%" stop-color={colorVar} stop-opacity="0" />
    </linearGradient>
  </defs>
  {#if value != null || samples.length > 0}
    <path d={areaPath} fill="url(#{gradId})" />
    <path
      d={linePath}
      fill="none"
      stroke={colorVar}
      stroke-width="1.75"
      stroke-linecap="round"
      stroke-linejoin="round"
    />
  {:else}
    <line
      x1="0"
      y1={H - PAD_Y}
      x2={W}
      y2={H - PAD_Y}
      stroke="var(--border)"
      stroke-width="1"
      stroke-dasharray="3 3"
    />
  {/if}
</svg>
