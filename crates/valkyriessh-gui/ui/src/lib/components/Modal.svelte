<script lang="ts">
  // A centered dialog over a scrim (tech-gui.md §2.2 forms/results). Same overlay
  // language as the command palette — role="dialog", Escape to dismiss, backdrop
  // click to close — but a solid raised surface for readable forms. Content is
  // passed in; the chrome (scrim, box, key handling) is fixed here so the snippet
  // dialogs don't each re-implement it.
  import { onDestroy, onMount, type Snippet } from 'svelte';
  import { get } from 'svelte/store';
  import { dialogs } from '#lib/stores/dialogs';

  let {
    label,
    onClose,
    backdropCloses = true,
    children
  }: { label: string; onClose: () => void; backdropCloses?: boolean; children: Snippet } = $props();

  // Dialogs can stack (the passphrase prompt opens on its own over any other):
  // Escape closes only the top one, and the one opened last is drawn on top.
  const id = Symbol('dialog');
  dialogs.update((open) => [...open, id]);
  onDestroy(() => {
    dialogs.update((open) => open.filter((d) => d !== id));
    // Portal teardown: the node was moved to <body> on mount, so remove it from
    // there explicitly — Svelte's live-walk removal won't find it under the
    // original parent and would otherwise leave a stale overlay behind.
    if (root.parentElement === document.body) document.body.removeChild(root);
  });

  // Issue 199 + inert: screens render their modals inside the shell's children, which
  // AppShell marks inert while any dialog is open — inert has no escape for
  // descendants, so a screen-mounted modal would freeze itself. Portaling to
  // <body> keeps every dialog out of any inert subtree. The root is position:fixed,
  // so the move is layout-neutral; explicit removal in onDestroy prevents leaks.
  let root: HTMLDivElement;
  onMount(() => {
    document.body.appendChild(root);
  });
  const layer = $derived(50 + $dialogs.indexOf(id));

  function onKeydown(e: KeyboardEvent): void {
    if (e.key === 'Escape' && get(dialogs).at(-1) === id) {
      e.preventDefault();
      onClose();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<div
  bind:this={root}
  class="fixed inset-0 flex items-start justify-center px-4 pt-[12vh] max-sm:px-1 max-sm:pt-[calc(env(safe-area-inset-top)+0.25rem)] max-[480px]:px-0.5 max-[480px]:pt-[calc(env(safe-area-inset-top)+0.125rem)]"
  style="z-index: {layer};"
  role="dialog"
  aria-modal="true"
  aria-label={label}
>
  <button
    type="button"
    tabindex="-1"
    aria-label="Dismiss"
    class="absolute inset-0 bg-overlay"
    onclick={() => backdropCloses && onClose()}
  ></button>

  <div
    class="modal-panel relative flex max-h-[76vh] w-full max-w-lg min-w-0 flex-col overflow-hidden rounded-2xl border border-default bg-surface-raised shadow-soft max-sm:max-h-[calc(100dvh-env(safe-area-inset-top)-env(safe-area-inset-bottom)-0.5rem)] max-sm:rounded-xl max-[480px]:rounded-lg"
  >
    {@render children()}
  </div>
</div>
