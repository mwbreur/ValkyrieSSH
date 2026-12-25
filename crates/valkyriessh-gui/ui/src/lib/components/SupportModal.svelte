<script lang="ts">
  // A brief, unobtrusive support dialog opened from the sidebar footer's paper-plane
  // button, offering links to the ValkyrieSSH GitHub repository and Discussions.
  // It is an overlay, never the active entity, so it leaves the exactly-one-active
  // invariant untouched (§2).
  import { Icon, type IconName } from '#lib/theme';
  import Logo from './Logo.svelte';
  import Modal from './Modal.svelte';
  import { support } from '#lib/stores/support';
  import { openExternal } from '#lib/ipc/openExternal';
  import { lastError } from '#lib/stores/notifications';

  type Link = { icon: IconName; title: string; locator: string; url: string };

  const links: Link[] = [
    {
      icon: 'star',
      title: 'Star it on GitHub',
      locator: 'github.com/mwbreur/ValkyrieSSH',
      url: 'https://github.com/mwbreur/ValkyrieSSH'
    },
    {
      icon: 'telegram',
      title: 'Join GitHub Discussions',
      locator: 'github.com/mwbreur/ValkyrieSSH/discussions',
      url: 'https://github.com/mwbreur/ValkyrieSSH/discussions'
    }
  ];

  let licensesOpen = $state(false);

  async function go(url: string): Promise<void> {
    try {
      await openExternal(url);
    } catch (e) {
      lastError.set(e instanceof Error ? e.message : String(e));
    }
  }
</script>

<Modal label="Support ValkyrieSSH" onClose={support.close}>
  <div class="relative min-w-0 break-words p-6 max-sm:p-3 max-[480px]:p-2 max-[320px]:p-1.5">
    <button
      type="button"
      class="absolute right-4 top-4 rounded-full p-1.5 text-muted transition hover:bg-surface-inset hover:text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus max-sm:right-2 max-sm:top-2 max-[480px]:right-1 max-[480px]:top-1"
      title="Close"
      aria-label="Close"
      onclick={support.close}
    >
      <Icon name="close" size={16} />
    </button>

    <div class="mb-5 flex min-w-0 items-center gap-2.5 max-sm:mb-3 max-[480px]:gap-1.5">
      <Logo size={20} />
      <span class="min-w-0 truncate text-sm font-bold tracking-wide">ValkyrieSSH</span>
    </div>

    <h2 class="break-words text-xl font-light leading-snug max-[480px]:text-base">
      Built for <span class="font-bold">every server</span> you manage.
    </h2>
    <p class="mt-3 break-words text-sm leading-relaxed text-muted max-[480px]:mt-2 max-[480px]:text-xs">
      Local-first, zero telemetry, and actively developed in the open. Feedback, bug reports,
      and feature ideas are always welcome.
    </p>

    <p class="mt-5 text-[11px] font-medium uppercase tracking-[0.18em] text-faint">
      Two small things help it grow
    </p>

    <div class="mt-2.5 space-y-2.5 max-[480px]:space-y-1.5">
      {#each links as link (link.url)}
        <button
          type="button"
          class="group flex min-w-0 w-full items-center gap-4 rounded-xl border border-default bg-surface px-4 py-3 text-left transition hover:border-strong hover:bg-surface-inset focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus max-sm:gap-2 max-sm:px-2 max-sm:py-2 max-[480px]:gap-1.5 max-[480px]:p-1.5"
          onclick={() => go(link.url)}
        >
          <span
            class="grid h-10 w-10 shrink-0 place-items-center rounded-full border border-default text-fg transition group-hover:border-strong max-[480px]:h-7 max-[480px]:w-7"
          >
            <Icon name={link.icon} />
          </span>
          <span class="min-w-0 flex-1">
            <span class="block break-words text-sm font-medium max-[480px]:text-xs">{link.title}</span>
            <span class="block min-w-0 truncate font-mono text-xs text-muted max-[480px]:text-[10px]">{link.locator}</span>
          </span>
          <span
            class="shrink-0 text-muted transition-transform group-hover:translate-x-0.5 max-[320px]:hidden"
            aria-hidden="true">→</span
          >
        </button>
      {/each}
    </div>

    <p class="mt-4 break-words text-xs leading-relaxed text-faint max-[480px]:mt-2 max-[480px]:text-[10px]">
      Release notes, announcements, and roadmap updates are posted on GitHub Discussions.
    </p>

    <div class="mt-4 border-t border-default pt-3">
      <button
        type="button"
        class="flex w-full items-center justify-between text-left text-xs font-medium text-muted transition hover:text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
        aria-expanded={licensesOpen}
        onclick={() => (licensesOpen = !licensesOpen)}
      >
        <span>Licenses &amp; Notices</span>
        <span class="font-mono text-[10px]">{licensesOpen ? '−' : '+'}</span>
      </button>
      {#if licensesOpen}
        <div
          class="mt-2 max-h-44 space-y-2 overflow-y-auto rounded-lg bg-surface-inset p-3 text-[11px] leading-relaxed text-muted"
        >
          <p class="font-medium text-fg">ValkyrieSSH — Apache License 2.0</p>
          <p>
            Copyright 2026 Michiel Breur (mwbreur). Licensed under the Apache License, Version 2.0.
          </p>
          <p>
            Includes portions derived from OmnySSH, originally created by Tim Hartmann under the
            Apache License 2.0, with substantial modifications across the core engine, TUI, desktop
            GUI, and Android app.
          </p>
          <p>
            Bundled open-source Rust crates and npm packages are licensed under their respective
            terms (MIT, Apache-2.0, ISC, BSD-2/3-Clause, Zlib, and MPL-2.0). Full license text and
            attribution are shipped in <code>LICENSE</code> and <code>NOTICE</code>.
          </p>
        </div>
      {/if}
    </div>
  </div>
</Modal>
