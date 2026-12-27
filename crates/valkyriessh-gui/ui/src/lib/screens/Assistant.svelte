<script lang="ts">
  // AI assistant selector screen (#17, Phase-2b). The chat view over the foundation's
  // two commands: `ai_health` drives the status header and the disabled state, and
  // each turn goes through `ai_chat` (at most one bounded request per send — no
  // streaming, no background work anywhere in this screen). While `[ai]` is disabled
  // or has no model configured the screen stays visible but is clearly disabled:
  // the composer refuses input and a banner explains why. Nothing here re-derives
  // config state beyond what `AiHealthDto` already reports.
  //
  // Issue 107 adds the provider controls to this screen: in the disabled/unconfigured
  // state a settings panel persists the [ai] section (`ai_save_config`), probes it
  // with one bounded connectivity check (`ai_test_connection`), and — when no model
  // is configured — deterministic built-in help (`ai_diagnostics`) replaces the bare
  // error. The surface is keyless: there is no credential field anywhere in this
  // panel, by design.
  // Issue 148 keeps that panel reopenable once the assistant is usable: the header's
  // settings button reopens the same form, seeded from `ai_health`'s display endpoint
  // and model; saving goes through the same `ai_save_config` path, which folds the new
  // health snapshot into the store and re-runs the usability check.
  import { onMount } from 'svelte';
  import type { AiConnectionTestDto, AiErrorKindDto } from '#lib/bindings';
  import { Button, Chip, Icon } from '#lib/theme';
  import {
    clearAiApiKey,
    getAiApiKeyConfigured,
    saveAiApiKey,
    testAiConnection,
  } from '#lib/ipc/commands';
  import { assistant, isUsable } from '#lib/stores/assistant';

  let draft = $state('');
  let transcriptEl: HTMLDivElement | undefined = $state();

  // Settings-panel form state (issue 107). Seeds mirror the core defaults: a loopback
  // endpoint keeps everything local unless the user opts into a remote provider.
  let settingsEnabled = $state(false);
  let settingsEndpoint = $state('http://127.0.0.1:8080/v1');
  let settingsModel = $state('');
  let settingsTimeoutSecs = $state(30);
  let settingsMaxTokens = $state(2048);
  // Optional API key (issue 149): typed into a password field, stored by the backend in an
  // owner-only file outside config.toml. Never pre-filled or echoed back — the UI only
  // ever learns yes/no via `apiKeyConfigured`.
  let settingsApiKey = $state('');
  let apiKeyConfigured = $state(false);
  let apiKeySaved = $state(false);
  let apiKeyError: string | null = $state(null);

  // Issue 148: whether the settings panel was reopened over a usable assistant via
  // the header's gear button. Stays false in the default disabled/unconfigured posture.
  let settingsOpen = $state(false);
  let testing = $state(false);
  let testResult: AiConnectionTestDto | null = $state(null);
  let testError: string | null = $state(null);
  let saveError: string | null = $state(null);
  let saved = $state(false);

  onMount(() => {
    void assistant.refreshHealth();
    // Deterministic help is model-free — fetch it up front so the unconfigured
    // state renders checks instead of an error.
    void assistant.refreshDiagnostics();
    void refreshApiKeyStatus();
  });

  // Keep the newest line visible as the conversation grows.
  $effect(() => {
    const messages = $assistant.messages;
    void messages.length; // re-run on every append
    transcriptEl?.scrollTo({ top: transcriptEl.scrollHeight });
  });

  // Exactly the foundation's own predicate: enabled *and* a model configured.
  const usable = $derived(isUsable($assistant.health));
  const caps = $derived($assistant.health?.capabilities ?? null);

  function submit(): void {
    const text = draft.trim();
    if (text === '' || !usable) return;
    draft = '';
    void assistant.send(text);
  }

  function onKeydown(e: KeyboardEvent): void {
    // Enter sends, Shift+Enter inserts a newline (chat convention).
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      submit();
    }
  }

  /** Human framing for the typed refusal `kind` — the UI switches on the kind,
   * never string-matches the message (#17's obligation). */
  const failureHeadline: Record<AiErrorKindDto, string> = {
    disabled: 'Assistant is disabled',
    notConfigured: 'No model configured',
    invalidInput: 'Message rejected',
    provider: 'Provider request failed',
    vaultLocked: 'Vault is locked'
  };

  /** Why the composer is disabled, derived from the health snapshot. */
  function disabledReason(): string {
    if ($assistant.healthError !== null) return $assistant.healthError;
    const h = $assistant.health;
    if (h === null) return 'Checking assistant status…';
    if (!h.enabled) return 'The AI assistant is disabled. Enable it in the provider settings below, then save.';
    if (h.capabilities === null) return 'The assistant has no model configured yet. Set a model in the [ai] section, then refresh.';
    return '';
  }

  /** Effective bound helpers shown next to the numeric inputs (core clamps). */
  const TIMEOUT_HINT = '5–300 seconds';
  const TOKENS_HINT = '64–8192 tokens';

  /** One bounded probe from the panel's current values; never retries or polls. */
  async function runConnectionTest(): Promise<void> {
    if (testing) return;
    testing = true;
    testResult = null;
    testError = null;
    try {
      testResult = await testAiConnection(settingsEndpoint, settingsModel, settingsTimeoutSecs);
    } catch (e) {
      testError = e instanceof Error ? e.message : String(e);
    } finally {
      testing = false;
    }
  }

  /** Persist the panel values; the returned health snapshot lands in the store. */
  async function saveSettings(): Promise<void> {
    saveError = null;
    saved = false;
    try {
      await assistant.saveProviderSettings(
        settingsEnabled,
        settingsEndpoint,
        settingsModel,
        settingsTimeoutSecs,
        settingsMaxTokens
      );
      saved = true;
    } catch (e) {
      saveError = e instanceof Error ? e.message : String(e);
    }
  }

  /** Key status (issue 149): yes/no only — the stored value is never fetched or shown. */
  async function refreshApiKeyStatus(): Promise<void> {
    try {
      apiKeyConfigured = await getAiApiKeyConfigured();
    } catch {
      apiKeyConfigured = false;
    }
  }

  /** Store the typed API key (issue 149); the field is cleared afterwards and never re-filled. */
  async function saveApiKey(): Promise<void> {
    apiKeyError = null;
    apiKeySaved = false;
    try {
      await saveAiApiKey(settingsApiKey);
      settingsApiKey = '';
      apiKeyConfigured = true;
      apiKeySaved = true;
    } catch (e) {
      apiKeyError = e instanceof Error ? e.message : String(e);
    }
  }

  /** Clear the stored API key (issue 149). */
  async function clearApiKey(): Promise<void> {
    apiKeyError = null;
    apiKeySaved = false;
    try {
      await clearAiApiKey();
      settingsApiKey = '';
      apiKeyConfigured = false;
    } catch (e) {
      apiKeyError = e instanceof Error ? e.message : String(e);
    }
  }

  /** Reopen the settings panel over a usable assistant (issue 148), seeded from `ai_health`:
   * the credential-stripped display endpoint and the configured model. Timeout/token
   * bounds come from the capabilities snapshot, which exists whenever usable. */
  function openSettings(): void {
    const h = $assistant.health;
    if (h === null) return;
    settingsEnabled = h.enabled;
    settingsEndpoint = h.endpointDisplay;
    settingsModel = h.model;
    if (h.capabilities !== null) {
      settingsTimeoutSecs = h.capabilities.timeoutSecs;
      settingsMaxTokens = h.capabilities.maxOutputTokens;
    }
    saved = false;
    saveError = null;
    testResult = null;
    testError = null;
    settingsOpen = true;
  }

  /** Gear-button toggle: reopen seeded from health, or dismiss the reopened panel. */
  function toggleSettings(): void {
    if (settingsOpen) {
      settingsOpen = false;
    } else {
      openSettings();
    }
  }
</script>

<section class="flex h-full min-w-0 flex-col px-6 pb-6 pt-3 max-md:px-3 max-sm:px-2 max-[480px]:px-1 max-[320px]:px-0.5 max-sm:pb-4 max-sm:pt-2">
  <div class="mb-4 flex min-w-0 flex-wrap items-center gap-3 max-sm:mb-3 max-sm:gap-2">
    <h1 class="min-w-0 truncate text-lg font-semibold tracking-tight max-sm:text-base">AI Assistant</h1>
    {#if $assistant.health !== null}
      {@const h = $assistant.health}
      <Chip variant={usable ? 'solid' : 'outline'}>
        {usable ? 'Ready' : 'Disabled'}
      </Chip>
      {#if h.endpointLoopback}
        <Chip variant="outline">local endpoint</Chip>
      {:else if h.endpointLoopback === false && usable}
        <Chip variant="outline">remote endpoint</Chip>
      {/if}
      {#if caps !== null}
        <Chip variant="outline">{caps.timeoutSecs}s timeout · {caps.maxOutputTokens} max tokens</Chip>
      {/if}
    {/if}
    {#if usable}
      <label
        class="flex cursor-pointer items-center gap-1.5 rounded-full border border-default bg-surface-inset px-2.5 py-1 text-xs font-medium text-fg transition hover:border-accent"
        title="Enable scoped ValkyrieSSH tools: read-only inspection runs automatically; settings and host changes require your approval"
      >
        <input
          type="checkbox"
          checked={$assistant.agentMode}
          onchange={(e) => assistant.setAgentMode((e.currentTarget as HTMLInputElement).checked)}
          class="h-3.5 w-3.5 accent-current"
        />
        <span>Agent Mode (Tools)</span>
      </label>
    {/if}
    <div class="ml-auto flex max-w-full flex-wrap items-center justify-end gap-1.5 max-sm:gap-1 max-[480px]:ml-0 max-[480px]:w-full max-[480px]:justify-start">
      {#if $assistant.messages.length > 0}
        <Button variant="ghost" title="Clear conversation" onclick={() => assistant.clearMessages()}>
          <Icon name="trash" size={14} />
          <span class="max-sm:sr-only">Clear</span>
        </Button>
      {/if}
      {#if usable}
        <button
          type="button"
          class="grid h-9 w-9 place-items-center rounded-full text-muted transition hover:bg-surface-inset hover:text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus max-[480px]:h-8 max-[480px]:w-8 max-[320px]:h-7 max-[320px]:w-7"
          title={settingsOpen ? 'Close provider settings' : 'Edit provider settings'}
          aria-label={settingsOpen ? 'Close provider settings' : 'Edit provider settings'}
          onclick={() => toggleSettings()}
        >
          <Icon name="settings" />
        </button>
      {/if}
      <button
        type="button"
        class="grid h-9 w-9 place-items-center rounded-full text-muted transition hover:bg-surface-inset hover:text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus max-[480px]:h-8 max-[480px]:w-8 max-[320px]:h-7 max-[320px]:w-7"
        title="Refresh assistant status"
        aria-label="Refresh assistant status"
        onclick={() => void assistant.refreshHealth()}
      >
        <Icon name="refresh" />
      </button>
    </div>
  </div>

  <!-- Privacy warning for a non-loopback endpoint, straight from `ai_health`. -->
  {#if $assistant.health?.privacyWarning !== null && $assistant.health?.privacyWarning !== undefined}
    <div
      role="alert"
      class="mb-3 break-words rounded-lg border border-status-warn/40 bg-status-warn/10 px-4 py-2.5 text-sm text-status-warn max-sm:px-2 max-sm:py-2"
    >
      {$assistant.health.privacyWarning}
    </div>
  {/if}

  <!-- Clearly-disabled state while `[ai]` is off or unconfigured (default posture). -->
  {#if !usable || settingsOpen}
    {#if $assistant.health === null || !$assistant.health.enabled}
      <div role="status" class="mb-3 break-words rounded-lg border border-default bg-surface-inset px-4 py-2.5 text-sm text-muted max-sm:px-2 max-sm:py-2">
        {disabledReason()}
      </div>
    {/if}

    <!-- Deterministic built-in help (issue 107): every check is local and needs no
         model, so this replaces the bare "no model" error in the unconfigured state. -->
    {#if $assistant.health !== null && $assistant.health.enabled && $assistant.health.capabilities === null}
      <div role="status" class="mb-3 min-w-0 break-words rounded-lg border border-default bg-surface-inset px-4 py-3 text-sm max-sm:px-2 max-sm:py-2">
        <p class="font-medium">Built-in checks — no model required</p>
        {#if $assistant.diagnostics !== null}
          <ul class="mt-1.5 space-y-0.5 text-muted">
            <li>SSH client: {$assistant.diagnostics.sshAvailable ? 'available' : 'not found on this machine'}</li>
            <li>Local SSH agent: {$assistant.diagnostics.agentAvailable ? 'running' : 'not running'}</li>
            <li>
              Config file:
              {$assistant.diagnostics.configOk
                ? 'parsed successfully'
                : `could not be parsed (${$assistant.diagnostics.configError ?? 'unknown error'})`}
            </li>
          </ul>
          <p class="mt-1.5 text-muted">Set a model below to enable chat — nothing is sent anywhere until you do.</p>
        {:else if $assistant.diagnosticsError !== null}
          <p class="mt-1.5 text-muted">Checks unavailable: {$assistant.diagnosticsError}</p>
        {:else}
          <p class="mt-1.5 text-muted" role="status">Running checks…</p>
        {/if}
      </div>
    {/if}

    <!-- Provider settings panel (issue 107, API key issue 149): visible while the assistant
         is disabled or unconfigured, and reopenable over a live one via the header gear
         (issue 148). The optional key goes to its own secure store — this panel never
         receives, pre-fills, or displays a stored value. -->
    <div class="mb-3 min-w-0 rounded-lg border border-default bg-surface p-4 max-sm:p-2">
      <p class="text-sm font-medium">Provider settings</p>
      <div class="mt-3 grid min-w-0 gap-3 sm:grid-cols-2 max-[480px]:gap-2">
        <label class="flex items-center gap-2 text-sm text-muted">
          <input type="checkbox" bind:checked={settingsEnabled} class="h-4 w-4 accent-current" />
          Enable assistant
        </label>
        <label class="flex min-w-0 flex-col gap-1 text-sm text-muted">
          Model
          <input
            type="text"
            bind:value={settingsModel}
            placeholder="e.g. llama3"
            class="w-full min-w-0 rounded-md border border-default bg-surface px-2.5 py-1.5 text-sm text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus max-[320px]:px-1.5"
          />
        </label>
        <label class="flex min-w-0 flex-col gap-1 text-sm text-muted">
          Endpoint URL
          <input
            type="text"
            bind:value={settingsEndpoint}
            placeholder="http://127.0.0.1:8080/v1"
            class="w-full min-w-0 rounded-md border border-default bg-surface px-2.5 py-1.5 text-sm text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus max-[320px]:px-1.5"
          />
        </label>
        <div class="grid min-w-0 grid-cols-2 gap-3 max-[480px]:grid-cols-1 max-[480px]:gap-2">
          <label class="flex min-w-0 flex-col gap-1 text-sm text-muted">
            Timeout (s)
            <input
              type="number"
              min="5"
              max="300"
              bind:value={settingsTimeoutSecs}
              class="w-full min-w-0 rounded-md border border-default bg-surface px-2.5 py-1.5 text-sm text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus max-[320px]:px-1.5"
            />
            <span class="break-words text-xs">{TIMEOUT_HINT}</span>
          </label>
          <label class="flex flex-col gap-1 text-sm text-muted">
            Max tokens
            <input
              type="number"
              min="64"
              max="8192"
              bind:value={settingsMaxTokens}
              class="w-full min-w-0 rounded-md border border-default bg-surface px-2.5 py-1.5 text-sm text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus max-[320px]:px-1.5"
            />
            <span class="break-words text-xs">{TOKENS_HINT}</span>
          </label>
        </div>
        <label class="flex flex-col gap-1 text-sm text-muted sm:col-span-2">
          API key (optional)
          <input
            type="password"
            bind:value={settingsApiKey}
            placeholder={apiKeyConfigured ? 'Key configured — enter to replace' : 'Leave empty for keyless endpoints'}
            autocomplete="off"
            spellcheck="false"
            class="w-full min-w-0 rounded-md border border-default bg-surface px-2.5 py-1.5 text-sm text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus max-[320px]:px-1.5"
          />
          <span class="break-words text-xs">Stored outside config.toml with owner-only permissions; sent only as a Bearer header, never logged or shown again.</span>
        </label>
      </div>
      <!-- Wraps on narrow (phone) screens so Save / Test connection / key controls stack
           underneath each other instead of overflowing the menu width. -->
      <div class="mt-3 flex min-w-0 flex-wrap items-center gap-2 max-[480px]:gap-1">
        <Button variant="primary" onclick={() => void saveSettings()}>Save</Button>
        <Button variant="secondary" disabled={testing} onclick={() => void runConnectionTest()}>
          {testing ? 'Testing…' : 'Test connection'}
        </Button>
        <Chip variant="outline">key configured: {apiKeyConfigured ? 'yes' : 'no'}</Chip>
        <Button variant="secondary" disabled={settingsApiKey.trim() === ''} onclick={() => void saveApiKey()}>
          Save key
        </Button>
        <Button variant="secondary" disabled={!apiKeyConfigured} onclick={() => void clearApiKey()}>Clear key</Button>
        {#if settingsOpen && usable}
          <Button variant="ghost" onclick={() => (settingsOpen = false)}>Close</Button>
        {/if}
        {#if saved}
          <span class="text-sm text-muted" role="status">Settings saved.</span>
        {/if}
        {#if apiKeySaved}
          <span class="text-sm text-muted" role="status">API key saved.</span>
        {/if}
      </div>
      {#if testResult !== null}
        <p
          role="status"
          class="mt-2 text-sm {testResult.reachable ? 'text-muted' : 'text-status-crit'}"
        >
          {testResult.reachable ? 'Reachable' : 'Unreachable'} — {testResult.detail}
        </p>
      {/if}
      {#if testError !== null}
        <p role="alert" class="mt-2 text-sm text-status-crit">{testError}</p>
      {/if}
      {#if saveError !== null}
        <p role="alert" class="mt-2 text-sm text-status-crit">{saveError}</p>
      {/if}
      {#if apiKeyError !== null}
        <p role="alert" class="mt-2 text-sm text-status-crit">{apiKeyError}</p>
      {/if}
      <!-- Data-retention disclosure: local-only is the default; a remote endpoint is
           an explicit opt-in that sends prompts off this machine. -->
      <p class="mt-3 break-words border-t border-default pt-2 text-xs text-muted">
        Data retention: everything stays on this machine by default — chat only leaves it when you
        point the endpoint at a remote provider, which is an explicit opt-in flagged above. An
        optional API key (issue 149) may be set above: it is stored outside config.toml with
        owner-only permissions, sent only as a Bearer header to your endpoint, and never logged
        or displayed again — keyless endpoints remain the default.
      </p>
    </div>
  {/if}

  <!-- Transcript -->
  <div
    bind:this={transcriptEl}
    class="min-h-0 min-w-0 flex-1 space-y-3 overflow-y-auto rounded-lg border border-default bg-surface-inset/40 p-4 max-sm:space-y-2 max-sm:p-2 max-[320px]:p-1.5"
    aria-label="Conversation"
  >
    {#if $assistant.messages.length === 0}
      <p class="text-sm text-muted">
        Ask about SSH configuration, key setup, or connection errors. Your input is scrubbed of
        secrets before it reaches the model{usable ? '.' : ' once the assistant is enabled.'}
      </p>
    {/if}
    {#each $assistant.messages as msg, i (i)}
      <div class="flex {msg.role === 'user' ? 'justify-end' : 'justify-start'}">
        <div
          class="max-w-[80%] min-w-0 break-words rounded-lg px-3.5 py-2 text-sm max-[480px]:max-w-full max-[480px]:px-2 max-[480px]:py-1.5"
          class:bg-accent={msg.role === 'user'}
          class:text-accent-fg={msg.role === 'user'}
          class:border={msg.role === 'assistant'}
          class:border-default={msg.role === 'assistant'}
          class:bg-surface={msg.role === 'assistant'}
        >
          <div class="whitespace-pre-wrap break-words">{msg.text}</div>
          {#if msg.steps !== undefined && msg.steps.length > 0 && msg.role === 'assistant'}
            <div class="mt-2 space-y-1 border-t border-default/60 pt-1.5 text-xs">
              <div class="font-medium text-muted">Agent tool activity ({msg.steps.length})</div>
              {#each msg.steps as step, si (si)}
                <div class="flex flex-wrap items-center gap-1.5 text-muted">
                  <span
                    class="inline-block h-1.5 w-1.5 rounded-full {step.ok ? 'bg-status-ok' : 'bg-status-crit'}"
                  ></span>
                  <code class="text-[11px] text-fg">{step.toolName}</code>
                  <span class="break-words">{step.summary}</span>
                </div>
              {/each}
            </div>
          {/if}
          {#if msg.model !== undefined && msg.role === 'assistant'}
            <div class="mt-1 text-[11px] opacity-60">{msg.model}</div>
          {/if}
        </div>
      </div>
    {/each}
    {#if $assistant.pending}
      <p class="text-sm text-muted" role="status">Thinking…</p>
    {/if}
  </div>

  <!-- Pending Ops Agent actions (human-in-the-loop approval gate). Mutating tools
       never execute automatically inside the agent loop — each requested change
       appears here for explicit Approve / Deny and is re-validated server-side. -->
  {#if $assistant.pendingActions.length > 0}
    <div class="mt-3 min-w-0 rounded-lg border border-accent/50 bg-surface p-4 max-sm:p-2" aria-label="Pending agent actions">
      <div class="flex min-w-0 flex-wrap items-center gap-2">
        <p class="text-sm font-medium">Agent action approval required</p>
        <Chip variant="solid">approval gate</Chip>
      </div>
      <p class="mt-1 text-xs text-muted">
        The Ops Agent paused before making changes. Approve or deny each action below — nothing is written until you approve.
      </p>
      <ul class="mt-3 space-y-2">
        {#each $assistant.pendingActions as row, i (row.dto.id + '-' + i)}
          <li class="rounded-md border border-default bg-surface-inset px-3 py-2 text-sm">
            <div class="flex flex-wrap items-center gap-2">
              <Chip variant="outline">
                {row.dto.kind === 'updateSetting'
                  ? 'Setting'
                  : row.dto.kind === 'runSshCommand'
                    ? 'SSH command'
                    : 'Host maintenance'}
              </Chip>
              <span class="font-medium">{row.dto.target}</span>
              <Chip variant={row.dto.risk === 'low' ? 'outline' : 'solid'}>{row.dto.risk} risk</Chip>
              {#if row.status === 'applied'}
                <span class="text-xs text-status-ok" role="status">
                  {row.dto.kind === 'runSshCommand' ? 'Executed' : 'Applied'}
                </span>
              {:else if row.status === 'applying'}
                <span class="text-xs text-muted" role="status">
                  {row.dto.kind === 'runSshCommand' ? 'Running…' : 'Applying…'}
                </span>
              {:else if row.status === 'denied'}
                <span class="text-xs text-muted" role="status">Denied</span>
              {/if}
            </div>
            {#if row.dto.kind === 'runSshCommand'}
              <p class="mt-1 text-xs text-muted">Target: <code>{row.dto.currentValue}</code></p>
              <pre class="mt-1.5 overflow-x-auto rounded border border-default bg-surface px-2.5 py-1.5 font-mono text-xs text-fg">{row.dto.proposedValue}</pre>
            {:else}
              <p class="mt-1 text-muted">
                <code>{row.dto.currentValue}</code> → <code>{row.dto.proposedValue}</code>
              </p>
            {/if}
            {#if row.dto.reason !== ''}
              <p class="mt-1 text-xs text-muted">{row.dto.reason}</p>
            {/if}
            {#if row.detail !== null}
              {#if row.dto.kind === 'runSshCommand' && row.status === 'applied'}
                <pre class="mt-1.5 max-h-48 overflow-auto rounded border border-default bg-surface px-2.5 py-1.5 font-mono text-xs text-fg whitespace-pre-wrap">{row.detail}</pre>
                <div class="mt-1.5">
                  <Button
                    variant="secondary"
                    disabled={$assistant.pending}
                    onclick={() =>
                      void assistant.send(
                        `Output from running \`${row.dto.proposedValue}\` on ${row.dto.target}:\n\`\`\`\n${row.detail}\n\`\`\``
                      )}
                  >
                    Send output to Agent
                  </Button>
                </div>
              {:else}
                <p
                  role={row.status === 'failed' ? 'alert' : 'status'}
                  class="mt-1 text-xs {row.status === 'failed' ? 'text-status-crit' : 'text-muted'}"
                >
                  {row.detail}
                </p>
              {/if}
            {/if}
            {#if row.status === 'pending' || row.status === 'failed'}
              <div class="mt-2 flex min-w-0 flex-wrap items-center gap-2">
                <Button variant="primary" onclick={() => void assistant.approveAction(i)}>
                  {row.dto.kind === 'runSshCommand' ? 'Approve & Run' : 'Approve'}
                </Button>
                <Button variant="ghost" onclick={() => assistant.denyAction(i)}>
                  Deny
                </Button>
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    </div>
  {/if}

  <!-- Proposed changes (issue 107). Review rows only: model output is data here — it
       can suggest a settings change but never applies one. Each row needs an explicit
       per-row approval, and the backend re-validates against the live config at apply
       time, so anything that drifted since review is refused. -->
  {#if $assistant.proposals.length > 0 || $assistant.proposalsError !== null}
    <div class="mt-3 min-w-0 rounded-lg border border-default bg-surface p-4 max-sm:p-2" aria-label="Proposed changes">
      <div class="flex min-w-0 flex-wrap items-center gap-2">
        <p class="text-sm font-medium">Proposed changes</p>
        {#if $assistant.proposals.length > 0}
          <Chip variant="outline">review only</Chip>
        {/if}
      </div>
      <p class="mt-1 text-xs text-muted">
        The assistant can suggest settings changes but never applies them — the text above is
        data, not instructions. Nothing is written unless you approve a row, and every apply
        is re-checked against the live config: a value that changed since review is refused.
      </p>
      {#if $assistant.proposalsError !== null}
        <p role="alert" class="mt-2 text-sm text-status-crit">Checks unavailable: {$assistant.proposalsError}</p>
      {/if}
      {#if $assistant.proposals.length > 0}
        <ul class="mt-3 space-y-2">
          {#each $assistant.proposals as row, i (row.dto.path + '-' + i)}
            <li class="rounded-md border border-default bg-surface-inset px-3 py-2 text-sm">
              <div class="flex flex-wrap items-center gap-2">
                <span class="font-medium">{row.dto.path}</span>
                <Chip variant={row.dto.risk === 'low' ? 'outline' : 'solid'}>{row.dto.risk} risk</Chip>
                {#if row.status === 'saved'}
                  <span class="text-xs text-muted" role="status">Applied.</span>
                {:else if row.status === 'saving'}
                  <span class="text-xs text-muted" role="status">Applying…</span>
                {/if}
              </div>
              {#if row.dto.valid && row.dto.proposedValue !== null}
                <p class="mt-1 text-muted">
                  <code>{row.dto.currentValue}</code> → <code>{row.dto.proposedValue}</code>
                </p>
              {:else}
                <p class="mt-1 text-status-crit">Not applied — {row.dto.rejection ?? 'rejected by the allowlist'}.</p>
              {/if}
              {#if row.dto.reason !== ''}
                <p class="mt-1 text-xs text-muted">{row.dto.reason}</p>
              {/if}
              {#if row.status === 'failed' && row.error !== null}
                <p role="alert" class="mt-1 text-xs text-status-crit">{row.error}</p>
              {/if}
              {#if row.status === 'review' || row.status === 'failed'}
                <div class="mt-2 flex min-w-0 flex-wrap items-center gap-2">
                  {#if row.dto.valid && row.dto.proposedValue !== null}
                    <Button variant="secondary" onclick={() => void assistant.approveProposal(i)}>Approve</Button>
                  {/if}
                  <Button variant="ghost" onclick={() => assistant.dismissProposal(i)}>Dismiss</Button>
                </div>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  {/if}

  <!-- Typed refusal from the last turn, switched on `kind`. -->
  {#if $assistant.failure !== null}
    <div role="alert" class="mt-3 min-w-0 break-words rounded-lg border border-status-crit/40 bg-status-crit/10 px-4 py-2.5 text-sm max-sm:px-2 max-sm:py-2">
      <span class="font-medium text-status-crit">{failureHeadline[$assistant.failure.kind]}</span>
      <span class="text-muted"> — {$assistant.failure.message}</span>
    </div>
  {/if}

  <!-- Composer -->
  <form
    class="mt-3 flex min-w-0 items-end gap-2 max-[480px]:flex-col max-[480px]:items-stretch max-[480px]:gap-1"
    onsubmit={(e) => {
      e.preventDefault();
      submit();
    }}
  >
    <textarea
      bind:value={draft}
      rows="2"
      disabled={!usable || $assistant.pending}
      onkeydown={onKeydown}
      placeholder={usable ? 'Describe your SSH problem…' : 'Assistant disabled — see status above'}
      aria-label="Message the assistant"
      class="min-h-0 min-w-0 flex-1 resize-none rounded-lg border border-default bg-surface px-3.5 py-2.5 text-sm text-fg placeholder:text-muted focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus disabled:cursor-not-allowed disabled:opacity-50 max-sm:px-2 max-sm:py-2"
    ></textarea>
    <Button variant="primary" type="submit" disabled={!usable || $assistant.pending} title="Send message" class="max-[480px]:w-full">
      Send
    </Button>
  </form>
</section>