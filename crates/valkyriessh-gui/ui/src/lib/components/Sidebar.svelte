<script lang="ts">
  // Left region (tech-gui.md §2): header (logo + collapse), the four entry points
  // (two selectors that hold a highlight, two spawners that open sessions), the
  // sessions list, and the footer (palette + theme toggle, §5.1). The active
  // highlight is the brand's accent inversion, so exactly one filled row — a
  // selector or a session — is visible at any moment (the §2 invariant, made legible).
  import { tick } from 'svelte';
  import Logo from './Logo.svelte';
  import ThemeToggle from './ThemeToggle.svelte';
  import BackgroundControls from './BackgroundControls.svelte';
  import { Button, Icon, StatusDot, type IconName } from '#lib/theme';
  import { activeEntity } from '#lib/stores/activeEntity';
  import {
    sessions,
    sessionLabel,
    sessionTitle,
    sessionStatusDot,
    type SessionKind
  } from '#lib/stores/sessions';
  import { derived } from 'svelte/store';
  import { sidebarEffectiveCollapsed, toggleSidebar } from '#lib/stores/ui';
  import { hosts } from '#lib/stores/hosts';
  import { theme, type Theme } from '#lib/stores/theme';
  import { terminalBackground } from '#lib/stores/background';
  import {
    rgbaFromHex,
    resolveTerminalBackground,
    sanitizeCustomBackground,
    type TerminalBackgroundOverride
  } from '#lib/theme/background';

  // issue 167: the rail/label split follows the *effective* width — auto-collapsed to the
  // icon rail on phone viewports (compact navigation that stays reachable while
  // collapsed) unless the user explicitly chose otherwise. The toggle records a
  // deliberate choice, so it wins from then on at every width.
  const sidebarCollapsed = derived(sidebarEffectiveCollapsed, (collapsed) => collapsed);
  import { spawnSession, requestCloseSession } from '#lib/stores/navigation';
  import { palette } from '#lib/stores/palette';
  import { support } from '#lib/stores/support';
  import { t, type MessageKey } from '#lib/i18n';

  // Reactive translate function (#63): re-binds whenever the language store changes.
  $: tr = $t;

  // Action-first spawn (tech-gui.md §2): a spawner opens the host-picker, then creates
  // a session of its kind for the chosen host. A dismissed picker spawns nothing.
  async function pickAndSpawn(kind: SessionKind): Promise<void> {
    const host = await palette.pickHost();
    if (host) spawnSession(kind, host.name);
  }

  type Selector = {
    kind: 'dashboard' | 'snippets' | 'assistant' | 'fleet';
    key: MessageKey;
    icon: IconName;
  };
  type Spawner = { kind: SessionKind; key: MessageKey; icon: IconName };

  const selectors: Selector[] = [
    { kind: 'dashboard', key: 'nav.dashboard', icon: 'dashboard' },
    { kind: 'snippets', key: 'nav.snippets', icon: 'snippets' },
    // AI assistant (#17, Phase-2b): a selector entry like the others. The screen
    // itself is clearly disabled while `[ai]` is disabled/unconfigured — the
    // entry stays visible so the state is discoverable, not hidden away.
    { kind: 'assistant', key: 'nav.assistant', icon: 'shield' },
    // Fleet health matrix (issue 221, F2 of 189): manual read-only scan over the scoped hosts.
    { kind: 'fleet', key: 'nav.fleet', icon: 'layers' }
  ];
  const selectorActions: Record<Selector['kind'], () => void> = {
    dashboard: () => activeEntity.selectDashboard(),
    snippets: () => activeEntity.selectSnippets(),
    assistant: () => activeEntity.selectAssistant(),
    fleet: () => activeEntity.selectFleet()
  };
  const spawners: Spawner[] = [
    { kind: 'sftp', key: 'nav.sftp', icon: 'sftp' },
    { kind: 'terminal', key: 'nav.terminal', icon: 'terminal' }
  ];

  // max-md:min-h-11 keeps every primary row at the ~44px touch-target floor on
  // phones (issue 167); desktop rows keep their compact padding.
  const rowBase =
    'flex w-full items-center gap-3 rounded-lg px-3 py-2 text-sm transition max-md:min-h-11';
  // The ring belongs on the focusable element, so it is applied to buttons only —
  // never the session-row wrapper div, where :focus-visible can never match.
  const focusRing = 'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus';
  const rowState = (active: boolean): string =>
    active
      ? 'bg-[var(--nav-active-bg)] text-fg border border-[var(--nav-active-border)] font-medium'
      : 'border border-transparent text-muted hover:bg-surface-inset hover:text-fg';

  // Per-terminal background override popover (terminal rows only). It is rendered
  // as a fixed sibling of the sidebar so the scroll list's overflow never clips it.
  let bgPopoverSessionId: number | null = null;
  let bgPopoverLeft = 0;
  let bgPopoverTop = 0;
  let bgPopoverEl: HTMLDivElement | undefined;
  let bgPopoverTrigger: HTMLButtonElement | undefined;

  function effectiveBackground(
    activeTheme: Theme,
    globalSetting: unknown,
    override: TerminalBackgroundOverride | undefined,
    connectionSetting: unknown
  ): TerminalBackgroundOverride {
    const custom = sanitizeCustomBackground(override);
    if (custom) return custom;
    const resolved = resolveTerminalBackground(activeTheme, globalSetting, connectionSetting, null);
    return { color: resolved.color, opacity: resolved.opacity };
  }

  $: bgPopoverSession =
    bgPopoverSessionId === null
      ? undefined
      : $sessions.find((s) => s.id === bgPopoverSessionId && s.kind === 'terminal');
  $: bgPopoverHost = bgPopoverSession
    ? $hosts.find((h) => h.name === bgPopoverSession.hostName)
    : undefined;
  $: bgPopoverBackground = bgPopoverSession
    ? effectiveBackground(
        $theme,
        $terminalBackground,
        bgPopoverSession.background,
        bgPopoverHost?.terminalBackground ?? null
      )
    : null;

  // Collapsing the sidebar or closing the session dismisses the popover.
  $: if ($sidebarCollapsed && bgPopoverSessionId !== null) closeBackgroundPopover();
  $: if (bgPopoverSessionId !== null && !bgPopoverSession) closeBackgroundPopover();

  function closeBackgroundPopover(): void {
    bgPopoverSessionId = null;
    bgPopoverTrigger = undefined;
  }

  function positionBackgroundPopover(): void {
    if (!bgPopoverTrigger || !bgPopoverEl) return;
    const margin = 8;
    const rect = bgPopoverTrigger.getBoundingClientRect();
    const width = bgPopoverEl.offsetWidth;
    const height = bgPopoverEl.offsetHeight;
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    let left = rect.right + margin;
    if (left + width > vw - margin) left = rect.left - width - margin;
    left = Math.max(margin, Math.min(left, vw - width - margin));
    const top = Math.max(margin, Math.min(rect.top, vh - height - margin));
    bgPopoverLeft = left;
    bgPopoverTop = top;
  }

  async function toggleBackgroundPopover(sessionId: number, e: MouseEvent): Promise<void> {
    if (bgPopoverSessionId === sessionId) {
      closeBackgroundPopover();
      return;
    }
    const trigger = e.currentTarget as HTMLButtonElement;
    bgPopoverSessionId = sessionId;
    bgPopoverTrigger = trigger;
    const rect = trigger.getBoundingClientRect();
    bgPopoverLeft = Math.max(8, rect.right + 8);
    bgPopoverTop = Math.max(8, rect.top);
    await tick();
    positionBackgroundPopover();
  }

  function changePopoverBackground(color: string, opacity: number): void {
    if (bgPopoverSessionId === null) return;
    sessions.setBackground(bgPopoverSessionId, { color, opacity });
  }

  function resetPopoverBackground(): void {
    if (bgPopoverSessionId === null) return;
    sessions.setBackground(bgPopoverSessionId, undefined);
  }

  function onWindowPointerDown(e: PointerEvent): void {
    if (bgPopoverSessionId === null) return;
    const target = e.target as Node | null;
    if (!target) return;
    if (bgPopoverEl?.contains(target) || bgPopoverTrigger?.contains(target)) return;
    closeBackgroundPopover();
  }

  function onWindowKeydown(e: KeyboardEvent): void {
    if (e.key !== 'Escape' || bgPopoverSessionId === null) return;
    e.preventDefault();
    const trigger = bgPopoverTrigger;
    closeBackgroundPopover();
    trigger?.focus();
  }

  function onWindowResize(): void {
    if (bgPopoverSessionId !== null) positionBackgroundPopover();
  }
</script>

<svelte:window onkeydown={onWindowKeydown} onpointerdown={onWindowPointerDown} onresize={onWindowResize} />

<aside
  class="app-sidebar col-start-1 row-start-1 flex h-full min-w-0 flex-col overflow-hidden border-r border-default bg-surface pt-[var(--titlebar-h)]"
  class:is-collapsed={$sidebarCollapsed}
>
  <!-- Flex partition: header + footer are shrink-0, the nav takes the remaining
       height and scrolls. Short-window rules in app.css compact the chrome and
       fold the sessions list into the nav scroll once height is scarce, so the
       five entry points and the four footer buttons can never overlap. -->
  <header
    class="sidebar-header flex shrink-0 items-center gap-2.5 px-3 py-4 max-sm:pt-10 {$sidebarCollapsed
      ? 'justify-center'
      : ''}"
  >
    {#if !$sidebarCollapsed}
      <Logo size={28} />
      <span class="flex-1 truncate text-base font-bold tracking-wide">ValkyrieSSH</span>
    {/if}
    <Button
      variant="icon"
      class="max-sm:h-12 max-sm:w-12"
      title={tr($sidebarCollapsed ? 'sidebar.expand' : 'sidebar.collapse')}
      onclick={() => toggleSidebar()}
    >
      <Icon name={$sidebarCollapsed ? 'expand' : 'collapse'} />
    </Button>
  </header>

  <div class="sidebar-body flex min-h-0 flex-1 flex-col overflow-hidden overscroll-contain">
    <!-- Entry points stay pinned; only the sessions list scrolls (tech-gui.md §2).
         Below the short-height breakpoints in app.css the body becomes the single
         scroll container (nav + footer), so every control stays reachable. -->
    <nav class="sidebar-nav flex min-h-0 flex-1 flex-col overflow-y-auto overscroll-contain px-2 py-2">
    <ul class="sidebar-entries shrink-0 space-y-1">
      {#each selectors as sel (sel.kind)}
        <li>
          <button
            type="button"
            class="{rowBase} {focusRing} {rowState($activeEntity.kind === sel.kind)} {$sidebarCollapsed
              ? 'justify-center'
              : ''}"
            title={tr(sel.key)}
            aria-current={$activeEntity.kind === sel.kind ? 'page' : undefined}
            onclick={() => selectorActions[sel.kind]()}
          >
            <Icon name={sel.icon} />
            {#if !$sidebarCollapsed}<span class="truncate">{tr(sel.key)}</span>{/if}
          </button>
        </li>
      {/each}
      {#each spawners as sp (sp.kind)}
        <li>
          <button
            type="button"
            class="{rowBase} {focusRing} {rowState(false)} {$sidebarCollapsed ? 'justify-center' : ''}"
            title={tr(sp.key)}
            onclick={() => pickAndSpawn(sp.kind)}
          >
            <Icon name={sp.icon} />
            {#if !$sidebarCollapsed}<span class="truncate">{tr(sp.key)}</span>{/if}
          </button>
        </li>
      {/each}
    </ul>

    {#if $sessions.length > 0}
      <ul
        class="sidebar-sessions mt-2 min-h-0 flex-1 space-y-1 overflow-y-auto border-t border-default pt-2"
      >
        {#each $sessions as s (s.id)}
          {@const active = $activeEntity.kind === 'session' && $activeEntity.id === s.id}
          <li>
            <div
              class="{rowBase} {rowState(active)} {$sidebarCollapsed ? 'justify-center' : 'pr-1'}"
            >
              <button
                type="button"
                class="flex min-w-0 items-center gap-2.5 rounded text-left {focusRing} {$sidebarCollapsed
                  ? ''
                  : 'flex-1'}"
                title={sessionTitle(s)}
                aria-label={sessionTitle(s)}
                aria-current={active ? 'true' : undefined}
                onclick={() => activeEntity.activateSession(s.id)}
              >
                {#if $sidebarCollapsed}
                  <span class="relative inline-flex shrink-0">
                    <Icon name={s.kind} />
                    <span class="absolute -right-1 -top-1">
                      <StatusDot status={sessionStatusDot[s.status]} size={7} />
                    </span>
                  </span>
                {:else}
                  <StatusDot status={sessionStatusDot[s.status]} />
                  <Icon name={s.kind} size={16} />
                  <span class="min-w-0 flex-1 truncate">{sessionLabel(s)}</span>
                {/if}
              </button>
              {#if !$sidebarCollapsed}
                {#if s.kind === 'terminal'}
                  <button
                    type="button"
                    class="inline-flex shrink-0 items-center justify-center rounded p-1 opacity-60 transition hover:opacity-100 {focusRing}"
                    title="Terminal background for {sessionLabel(s)}"
                    aria-label="Terminal background for {sessionLabel(s)}"
                    aria-haspopup="dialog"
                    aria-expanded={bgPopoverSessionId === s.id}
                    aria-controls={bgPopoverSessionId === s.id
                      ? 'sidebar-terminal-background-popover'
                      : undefined}
                    onclick={(e) => void toggleBackgroundPopover(s.id, e)}
                  >
                    {#if s.background}
                      <span
                        class="block h-3.5 w-3.5 rounded-full border border-default"
                        style="background-color: {rgbaFromHex(s.background.color, s.background.opacity)};"
                        aria-hidden="true"
                      ></span>
                    {:else}
                      <Icon name="palette" size={14} />
                    {/if}
                  </button>
                {/if}
                <button
                  type="button"
                  class="shrink-0 rounded p-1 opacity-60 transition hover:opacity-100 {focusRing}"
                  title="Close {sessionLabel(s)}"
                  aria-label="Close {sessionLabel(s)}"
                  onclick={() => requestCloseSession(s.id)}
                >
                  <Icon name="close" size={14} />
                </button>
              {/if}
            </div>
          </li>
        {/each}
      </ul>
    {/if}
  </nav>

  <footer
    class="sidebar-footer flex shrink-0 border-t border-default px-2 py-3 {$sidebarCollapsed
      ? 'flex-col items-center gap-1'
      : 'items-center gap-1'}"
  >
    <Button variant="icon" title={tr('footer.commandPalette')} onclick={() => palette.open()}>
      <Icon name="command" />
    </Button>
    <ThemeToggle />
    <!-- Support/about overlay: free + open-source note and the two ways to help.
         Opens a modal, not a screen, so it holds no highlight and never becomes the
         active entity (§2). Sits left of the gear, icon-only so it survives collapse. -->
    <Button
      variant="icon"
      class="max-md:h-11 max-md:w-11"
      title={tr('footer.support')}
      onclick={() => support.open()}
    >
      <Icon name="telegram" />
    </Button>
    <!-- Settings is a selector-like screen; the gear holds the active highlight like
         Dashboard/Snippets do, and stays icon-only so it survives collapse (§5.1). -->
    <button
      type="button"
      class="grid h-9 w-9 max-md:h-11 max-md:w-11 place-items-center rounded-full transition {focusRing} {$activeEntity.kind ===
      'settings'
        ? 'bg-accent text-accent-fg'
        : 'text-muted hover:bg-surface-inset hover:text-fg'}"
      title={tr('footer.settings')}
      aria-label={tr('footer.settings')}
      aria-current={$activeEntity.kind === 'settings' ? 'page' : undefined}
      onclick={() => activeEntity.selectSettings()}
    >
      <Icon name="settings" />
    </button>
  </footer>
  </div>
</aside>

{#if bgPopoverSession && bgPopoverBackground}
  <div
    bind:this={bgPopoverEl}
    id="sidebar-terminal-background-popover"
    role="dialog"
    aria-label="Terminal background for {sessionLabel(bgPopoverSession)}"
    class="fixed z-40 w-72 max-w-[calc(100vw-1rem)] space-y-2 rounded-xl border border-default bg-surface-raised p-3 shadow-soft max-[320px]:p-2"
    style="left: {bgPopoverLeft}px; top: {bgPopoverTop}px;"
  >
    <div class="min-w-0">
      <p class="truncate text-sm font-semibold">{sessionLabel(bgPopoverSession)}</p>
      <p class="text-xs text-muted">
        {sessionTitle(bgPopoverSession)} · Terminal background
      </p>
    </div>
    <BackgroundControls
      color={bgPopoverBackground.color}
      opacity={bgPopoverBackground.opacity}
      resetLabel="Use connection default"
      onChange={changePopoverBackground}
      onReset={resetPopoverBackground}
      hint="Applies to this terminal until it is closed."
    />
  </div>
{/if}
