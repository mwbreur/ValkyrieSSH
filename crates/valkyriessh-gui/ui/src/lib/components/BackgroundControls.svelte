<script lang="ts">
  // Reusable background editor: native colour picker + validated hex field +
  // opacity slider + optional reset. Used by Settings (window/global terminal) and
  // reusable for per-connection or per-session override popovers. Semantic tokens
  // only — the effective colour comes from props/CSS variables, never from literals.
  import { untrack } from 'svelte';
  import {
    FALLBACK_BACKGROUND_HEX,
    clampOpacity,
    normalizeHex
  } from '#lib/theme/background';

  let {
    color,
    opacity,
    onChange,
    onReset = undefined,
    resetLabel = 'Use theme default',
    resetDisabled = false,
    hint = '',
    showReset = true,
    colorLabel = 'Background colour',
    hexLabel = 'Background colour hex value',
    opacityLabel = 'Background opacity'
  }: {
    color: string;
    opacity: number;
    onChange: (color: string, opacity: number) => void;
    onReset?: () => void;
    resetLabel?: string;
    resetDisabled?: boolean;
    hint?: string;
    showReset?: boolean;
    colorLabel?: string;
    hexLabel?: string;
    opacityLabel?: string;
  } = $props();

  const effectiveColor = $derived(normalizeHex(color) ?? FALLBACK_BACKGROUND_HEX);
  const effectiveOpacity = $derived(clampOpacity(opacity));

  const initialColor = untrack(() => effectiveColor);
  let hexText = $state(initialColor);
  let hexValid = $state(true);
  let lastColor = initialColor;
  let editing = false;

  $effect(() => {
    const next = effectiveColor;
    if (next === lastColor) return;
    lastColor = next;
    if (!editing) {
      hexText = next;
      hexValid = true;
    }
  });

  function emit(nextColor: string, nextOpacity: number): void {
    const normalized = normalizeHex(nextColor);
    if (normalized === null) return;
    onChange(normalized, clampOpacity(nextOpacity));
  }

  function onColorPick(e: Event): void {
    const value = normalizeHex((e.currentTarget as HTMLInputElement).value);
    if (value !== null) emit(value, effectiveOpacity);
  }

  function onHexInput(e: Event): void {
    const value = (e.currentTarget as HTMLInputElement).value;
    hexText = value;
    const normalized = normalizeHex(value);
    hexValid = normalized !== null;
    if (normalized !== null && normalized !== effectiveColor) {
      emit(normalized, effectiveOpacity);
    }
  }

  function onHexFocus(): void {
    editing = true;
  }

  function onHexBlur(): void {
    editing = false;
    const normalized = normalizeHex(hexText);
    if (normalized !== null) {
      hexText = normalized;
      hexValid = true;
    } else {
      hexText = effectiveColor;
      hexValid = true;
    }
  }

  function onOpacityInput(e: Event): void {
    const value = (e.currentTarget as HTMLInputElement).valueAsNumber;
    emit(effectiveColor, clampOpacity(value));
  }
</script>

<div class="flex min-w-0 max-w-full flex-wrap items-center gap-2">
  <input
    type="color"
    value={effectiveColor}
    aria-label={colorLabel}
    class="h-8 w-10 shrink-0 cursor-pointer rounded-lg border border-default bg-surface-inset p-0.5 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
    oninput={onColorPick}
  />
  <input
    type="text"
    value={hexText}
    aria-label={hexLabel}
    aria-invalid={!hexValid}
    spellcheck="false"
    autocomplete="off"
    class="w-24 min-w-0 max-w-full rounded-lg border bg-surface-inset px-2 py-1.5 font-mono text-xs text-fg outline-none focus-visible:ring-2 focus-visible:ring-focus max-[320px]:w-20 {hexValid
      ? 'border-default'
      : 'border-status-crit'}"
    onfocus={onHexFocus}
    oninput={onHexInput}
    onblur={onHexBlur}
  />
  <div class="flex min-w-0 flex-1 basis-32 items-center gap-2 max-[320px]:basis-full">
    <input
      type="range"
      min="0"
      max="100"
      step="1"
      value={effectiveOpacity}
      aria-label={opacityLabel}
      class="h-1.5 min-w-0 flex-1 cursor-pointer [accent-color:var(--accent)]"
      oninput={onOpacityInput}
    />
    <span class="w-9 shrink-0 text-right font-mono text-xs tabular-nums text-muted max-[320px]:w-8">
      {effectiveOpacity}%
    </span>
  </div>
  {#if showReset && onReset}
    <button
      type="button"
      disabled={resetDisabled}
      aria-label={resetLabel}
      class="max-w-full rounded-full px-2.5 py-1 text-xs font-medium text-muted transition hover:bg-surface-inset hover:text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus disabled:cursor-not-allowed disabled:opacity-40 max-[320px]:px-1.5 max-[320px]:text-[10px]"
      onclick={() => onReset?.()}
    >
      {resetLabel}
    </button>
  {/if}
  {#if hint}
    <p class="basis-full text-xs text-muted">{hint}</p>
  {/if}
</div>
