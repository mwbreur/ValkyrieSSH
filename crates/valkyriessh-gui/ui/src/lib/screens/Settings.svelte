<script lang="ts">
  // Minimal settings (tech-gui.md §4.3): the light/dark theme mirrored from the sidebar
  // (§5.1), the metric auto-refresh interval and the tray (tauri-plugin-store UI prefs),
  // and the update preferences (`check_on_startup`) + a manual update check. Update prefs
  // persist to the shared config via `save_update_config`; the rest are frontend prefs.
  import { onMount } from 'svelte';
  import { syncConfigWarning } from '#lib/stores/syncWarning';
  import type {
    CloudSyncStatusDto,
    ConflictDto,
    GenerationMetaDto,
    SyncPreviewDto,
    SyncPushPreviewDto,
    UpdateConfigDto
  } from '#lib/bindings';
  import { Surface, Icon } from '#lib/theme';
  import Select from '#lib/components/Select.svelte';
  import BackgroundControls from '#lib/components/BackgroundControls.svelte';
  import DiagnosticsCentre from '#lib/components/DiagnosticsCentre.svelte';
  import { theme } from '#lib/stores/theme';
  import { windowBackground, terminalBackground } from '#lib/stores/background';
  import {
    DEFAULT_BACKGROUND,
    normalizeHex,
    resolveTerminalBackground,
    resolveWindowBackground
  } from '#lib/theme/background';
  import {
    FONT_PRESETS,
    MAX_TERMINAL_FONT_SIZE,
    MIN_COLS_OPTIONS,
    MIN_TERMINAL_FONT_SIZE,
    terminalFont
  } from '#lib/stores/terminalFont';
  import { streamerMode } from '#lib/stores/streamer';
  import { refreshInterval, REFRESH_OPTIONS } from '#lib/stores/settings';
  import { traySupport, trayBehavior } from '#lib/stores/tray';
  import { clipboardPrefs, type RightClick } from '#lib/stores/clipboard';
  import { confirmQuit } from '#lib/stores/quit';
  import { isMac, isMobile } from '#lib/platform';
  import { offerUpdate } from '#lib/stores/update';
  import {
    lastError,
    notificationTimeout,
    NOTIFICATION_TIMEOUT_OPTIONS
  } from '#lib/stores/notifications';
  import {
    checkUpdate,
    loadSyncStatus,
    previewSync,
    applySync,
    forceSyncImport,
    clearLocalSyncData,
    pushSync,
    previewPushSync,
    applyPushSync,
    listSyncHistory,
    listSyncConflicts,
    resolveSyncConflict,
    previewRestore,
    applyRestore,
    saveSyncConfig,
    setCloudSyncToken,
    loadUpdateConfig,
    saveUpdateConfig,
    saveGeneralConfig
  } from '#lib/ipc/commands';
  import { setKeyPersistence } from '#lib/ipc/commands';
  import { installedVersion } from '#lib/ipc/appInfo';
  import { generalConfigStore } from '#lib/stores/generalConfig';
  import { setPersistEnabled } from '#lib/stores/sessions';
  import { confirmationsStore } from '#lib/stores/confirmations';
  import { thresholdsStore } from '#lib/stores/thresholds';
  import { saveConfirmationsConfig, saveThresholdConfig } from '#lib/ipc/commands';
  import { LANG_LABELS, lang, setLang, t, type Lang } from '#lib/i18n';

  // Reactive translate function (#63): re-binds whenever the language store changes.
  const tr = $derived($t);

  // Effective appearance previews for the global window/terminal background rows.
  // The stores keep `color: null` to follow the light/dark theme; only an explicit
  // user pick stores a concrete hex, while slider moves preserve the null default.
  const windowResolved = $derived(resolveWindowBackground($theme, $windowBackground));
  const terminalGlobalResolved = $derived(
    resolveTerminalBackground($theme, $terminalBackground)
  );
  const windowBackgroundIsDefault = $derived(
    $windowBackground.color === null && $windowBackground.opacity === DEFAULT_BACKGROUND.opacity
  );
  const terminalBackgroundIsDefault = $derived(
    $terminalBackground.color === null &&
      $terminalBackground.opacity === DEFAULT_BACKGROUND.opacity
  );

  function changeWindowBackground(color: string, opacity: number): void {
    const followsTheme =
      $windowBackground.color === null && normalizeHex(color) === windowResolved.color;
    windowBackground.update({ color: followsTheme ? null : color, opacity });
  }

  function changeTerminalBackground(color: string, opacity: number): void {
    const followsTheme =
      $terminalBackground.color === null && normalizeHex(color) === terminalGlobalResolved.color;
    terminalBackground.update({ color: followsTheme ? null : color, opacity });
  }

  function resetWindowBackground(): void {
    windowBackground.set({ ...DEFAULT_BACKGROUND });
  }

  function resetTerminalBackground(): void {
    terminalBackground.set({ ...DEFAULT_BACKGROUND });
  }

  const message = (e: unknown): string => (e instanceof Error ? e.message : String(e));
  const formatInterval = (secs: number): string => (secs < 60 ? `${secs}s` : `${secs / 60}m`);

  let updateConfig = $state<UpdateConfigDto | null>(null);
  let version = $state<string | null>(null);

  // Raw external editor command used for large remote files.
  // Examples: zed --wait, code --wait, nvim, hx
  let editorSelection = $state('');
  let largeFileMb = $state(5);
  let promptLargeFiles = $state(true);
  let autoUploadExternal = $state(false);
  // Metric warning/critical levels (issue #53), seeded from the shared config on mount.
  let warnPercent = $state(60);
  let critPercent = $state(85);
  let thresholdError = $state<string | null>(null);
  let osc52Enabled = $state(true);
  let persistSessions = $state(false);
  type CheckState =
    | { kind: 'idle' }
    | { kind: 'checking' }
    | { kind: 'upToDate' }
    | { kind: 'available'; version: string }
    | { kind: 'error'; message: string };
  let check = $state<CheckState>({ kind: 'idle' });

  // Cloud sync (#66 phase 3): the [cloud-sync] config lives in the shared config;
  // the session sync key is held in memory only for the duration of one call —
  // never written to storage, config, or logs (design doc §2).
  let syncStatus = $state<CloudSyncStatusDto | null>(null);
  let syncEnabled = $state(false);
  let syncBackend = $state('local');
  let syncUrl = $state('');
  let syncUsername = $state('');
  let syncCloudTokenInput = $state('');
  // Selective per-entry sync (#98): which allowlisted entries this machine pushes.
  let syncEntriesHosts = $state(true);
  let syncEntriesSettings = $state(true);
  let syncEntriesVaultRefs = $state(true);
  let syncKey = $state('');
  // Opt-in background periodic sync (#99): master switch + cadence in minutes.
  let bgSync = $state(false);
  let bgIntervalMins = $state(60);
  // Issues 169/182: opt-in Keystore persistence of the session key so OS-scheduled
  // background rounds (Android) survive restarts without re-entry. Flag only — the key lives in the store.
  let persistedKey = $state(false);
  let syncBusy = $state(false);
  let syncError = $state<string | null>(null);
  let syncNotice = $state<string | null>(null);
  // Issue 292: preserved cross-device divergences awaiting an explicit resolve.
  let syncConflicts = $state<ConflictDto[] | null>(null);
  let conflictsError = $state<string | null>(null);
  let conflictsNotice = $state<string | null>(null);
  // Issue 122 (push/history divergence): durable-but-diverged outcomes (partial push, missed restore point) —
  // shown like an error but not fatal; the push itself succeeded.
  let syncWarning = $state<string | null>(null);
  let syncPreviewResult = $state<SyncPreviewDto | null>(null);
  // Issue 170 — outgoing push preview: the mirror of the import-preview flow below.
  // "Preview push" classifies every selected entry against the remote manifest without
  // writing anything; Confirm applies through `sync_push_apply`, which is fingerprint-
  // bound to exactly this preview (a changed plan demands a re-preview, never a silent push).
  let pushPreview = $state<SyncPushPreviewDto | null>(null);
  // Per-entry review checkboxes: every listed action must stay checked for Confirm to arm.
  // The backend pushes exactly the previewed plan, so unchecking means "stop and re-preview"
  // rather than a partial push (selective-sync toggles above govern what is selected).
  let pushChecked = $state<Record<string, boolean>>({});

  // Issue 169 remainder: flip the persistence opt-in — on Android this seals or deletes the
  // Keystore entry for the currently held session key (error path reverts the switch).
  async function toggleKeyPersistence(): Promise<void> {
    syncBusy = true;
    try {
      const result = await setKeyPersistence(persistedKey);
      applySyncStatus(result);
    } catch (err) {
      persistedKey = !persistedKey; // revert — the switch follows the real flag
      syncError = message(err);
    } finally {
      syncBusy = false;
    }
  }

  const pushAllChecked = $derived(
    pushPreview !== null && pushPreview.changes.every((c) => pushChecked[c.entryId] === true),
  );

  function applySyncStatus(status: CloudSyncStatusDto): void {
    syncStatus = status;
    syncEnabled = status.enabled;
    syncBackend = status.backend;
    syncUrl = status.url;
    syncUsername = status.username;
    syncEntriesHosts = status.syncEntries.includes('hosts');
    syncEntriesSettings = status.syncEntries.includes('settings');
    syncEntriesVaultRefs = status.syncEntries.includes('vault-refs');
    bgSync = status.backgroundSync;
    bgIntervalMins = status.syncIntervalMins;
    persistedKey = status.persistedSessionKey;
  }

  /// The selected entry ids in stable allowlist order, for `sync_configure`.
  function selectedSyncEntries(): string[] {
    const ids: string[] = [];
    if (syncEntriesHosts) ids.push('hosts');
    if (syncEntriesSettings) ids.push('settings');
    if (syncEntriesVaultRefs) ids.push('vault-refs');
    return ids;
  }

  // Entry definitions for the selective-sync toggles (#98). Plain const so it can be
  // referenced from the markup without {@const} placement rules.
  const entryToggles = [
    { id: 'hosts', label: 'Hosts', hint: 'The host list (no secrets ever).', get on() { return syncEntriesHosts; } },
    { id: 'settings', label: 'Settings subset', hint: 'UI preferences and confirmation prompts.', get on() { return syncEntriesSettings; } },
    { id: 'vault-refs', label: 'Vault references', hint: 'Host names that have a stored secret — names only.', get on() { return syncEntriesVaultRefs; } },
  ];

  async function saveSyncPrefs(): Promise<void> {
    syncBusy = true;
    syncError = null;
    syncNotice = null;
    syncWarning = null;
    // Snapshot every flag the UI may have flipped optimistically (the Periodic-sync
    // switch toggles before saving); a failed save reverts them all instead of
    // leaving the UI claiming flags the backend never accepted (issue 204, same contract
    // as toggleKeyPersistence's revert).
    const snapshot = {
      syncEnabled,
      syncBackend,
      syncUrl,
      syncUsername,
      syncEntriesHosts,
      syncEntriesSettings,
      syncEntriesVaultRefs,
      bgSync,
      bgIntervalMins,
    };
    try {
      applySyncStatus(
        await saveSyncConfig(
          syncEnabled,
          syncBackend,
          syncUrl.trim(),
          syncUsername.trim(),
          selectedSyncEntries(),
          bgSync,
          bgIntervalMins
        )
      );
      syncNotice = 'Cloud-sync settings saved.';
    } catch (e) {
      syncEnabled = snapshot.syncEnabled;
      syncBackend = snapshot.syncBackend;
      syncUrl = snapshot.syncUrl;
      syncUsername = snapshot.syncUsername;
      syncEntriesHosts = snapshot.syncEntriesHosts;
      syncEntriesSettings = snapshot.syncEntriesSettings;
      syncEntriesVaultRefs = snapshot.syncEntriesVaultRefs;
      bgSync = snapshot.bgSync;
      bgIntervalMins = snapshot.bgIntervalMins;
      syncError = message(e);
    } finally {
      syncBusy = false;
    }
  }

  async function runSyncPreview(): Promise<void> {
    if (syncKey === '') {
      syncError = 'Enter the session sync key to preview.';
      return;
    }
    syncBusy = true;
    syncError = null;
    syncNotice = null;
    syncWarning = null;
    syncPreviewResult = null;
    try {
      syncPreviewResult = await previewSync(syncKey);
    } catch (e) {
      syncError = message(e);
    } finally {
      syncBusy = false;
    }
  }

  // The rendered preview above *is* the confirmation surface: Apply only exists
  // after a preview, and conflicts are confirmed explicitly by this click.
  async function runSyncApply(): Promise<void> {
    if (syncPreviewResult === null) return;
    syncBusy = true;
    syncError = null;
    syncNotice = null;
    syncWarning = null;
    try {
      const report = await applySync(syncKey, syncPreviewResult.conflictCount > 0);
      syncNotice = `Import applied — ${report.applied.length} updated, ${report.skipped.length} skipped.`;
      syncPreviewResult = null;
    } catch (e) {
      syncError = message(e);
    } finally {
      syncBusy = false;
    }
  }

  // Wedged-state escape hatch (issue lineage 248/269): the cloud snapshot wins
  // wholesale regardless of the drift/conflict classification above. Gated on an
  // explicit confirmation naming exactly what gets replaced; remote store untouched.
  async function runForceImport(): Promise<void> {
    if (syncKey === '') {
      syncError = 'Enter the session sync key to force import.';
      return;
    }
    const ok = window.confirm(
      'Overwrite local with the server copy?\n\n' +
      'This replaces your local hosts.toml and the synced settings subset WHOLESALELY ' +
      'with the cloud snapshot, adopts the server baselines/origin stamps, and removes ' +
      'locally copied entries the server tombstoned. Local-only edits inside those files ' +
      'are lost. Your remote store is NOT touched.',
    );
    if (!ok) return;
    syncBusy = true;
    syncError = null;
    syncNotice = null;
    syncWarning = null;
    try {
      const report = await forceSyncImport(syncKey);
      syncNotice = `Force import applied — ${report.applied.length} overwritten/removed, ${report.skipped.length} skipped.`;
      syncPreviewResult = null;
    } catch (e) {
      syncError = message(e);
    } finally {
      syncBusy = false;
    }
  }

  // Wedged-state escape hatch: erase the LOCAL synced copies + sync baseline so the
  // next pull rebuilds cleanly. Confirmed first — local-only state inside those files
  // is lost; vault secrets and restore generations are untouched. No key needed.
  async function runClearLocal(): Promise<void> {
    const ok = window.confirm(
      'Clear local sync data?\n\n' +
      'This erases the local synced copies (hosts, settings) and the sync baseline so ' +
      'the next pull rebuilds cleanly from the cloud. Anything you edited ONLY on this ' +
      'machine inside those files is lost. Vault secrets and sealed restore generations ' +
      'are NOT touched.',
    );
    if (!ok) return;
    syncBusy = true;
    syncError = null;
    syncNotice = null;
    syncWarning = null;
    try {
      const report = await clearLocalSyncData();
      const names = report.removed.length > 0 ? report.removed.join(', ') : 'nothing';
      syncNotice = `Local sync data cleared — removed: ${names}${report.baselineCleared ? '; sync baseline erased' : ''}. Next pull rebuilds cleanly.`;
      syncPreviewResult = null;
    } catch (e) {
      syncError = message(e);
    } finally {
      syncBusy = false;
    }
  }

  async function runSyncPush(): Promise<void> {
    if (syncKey === '') {
      syncError = 'Enter the session sync key to push.';
      return;
    }
    syncBusy = true;
    syncError = null;
    syncNotice = null;
    syncWarning = null;
    try {
      const result = await pushSync(syncKey);
      syncNotice = `Pushed: ${result.pushed.join(', ')}.`;
      if (result.warnings.length > 0) syncWarning = result.warnings.join(' ');
      void loadHistory(); // a successful push sealed a new restore generation (issue 106)
    } catch (e) {
      syncError = message(e);
    } finally {
      syncBusy = false;
    }
  }

  async function runPushPreview(): Promise<void> {
    if (syncKey === '') {
      syncError = 'Enter the session sync key to preview a push.';
      return;
    }
    syncBusy = true;
    syncError = null;
    syncNotice = null;
    syncWarning = null;
    pushPreview = null;
    try {
      pushPreview = await previewPushSync(syncKey);
      pushChecked = Object.fromEntries(pushPreview.changes.map((c) => [c.entryId, true]));
    } catch (e) {
      syncError = message(e);
    } finally {
      syncBusy = false;
    }
  }

  // Confirm exists only after a preview and only while every listed change is checked;
  // `confirm_conflicts` mirrors the import flow — conflicts are confirmed by this click.
  async function runPushApply(): Promise<void> {
    if (pushPreview === null || !pushAllChecked) return;
    syncBusy = true;
    syncError = null;
    syncNotice = null;
    syncWarning = null;
    try {
      const result = await applyPushSync(syncKey, pushPreview.conflictCount > 0);
      syncNotice = `Pushed: ${result.pushed.join(', ')}.`;
      if (result.warnings.length > 0) syncWarning = result.warnings.join(' ');
      pushPreview = null;
      void loadHistory(); // a successful push sealed a new restore generation (issue 106)
    } catch (e) {
      const msg = message(e);
      syncError = msg.includes('changed since the preview')
        ? 'The push plan changed since the preview — re-run “Preview push” and confirm the new plan.'
        : msg;
    } finally {
      syncBusy = false;
    }
  }

  // Sync restore history (issue 106): sealed generations recorded after each push.
  // Listing needs no key; preview and apply reuse the session sync key field above —
  // entered per call, never stored. Apply is gated by an explicit confirmation
  // checkbox so nothing can be restored without seeing the preview first (and the
  // backend refuses destructive plans without `confirmed` as a second gate).
  let historyGenerations = $state<GenerationMetaDto[] | null>(null);
  let historyError = $state<string | null>(null);
  let historyNotice = $state<string | null>(null);
  let historyPreview = $state<SyncPreviewDto | null>(null);
  let historySelectedId = $state<string | null>(null);
  let restoreConfirmed = $state(false);

  /// A restore is destructive when it would replace, overwrite or conflict with
  /// local entries — mirrors the backend's refusal rule for unconfirmed applies.
  function restoreIsDestructive(preview: SyncPreviewDto): boolean {
    return preview.conflictCount > 0 || preview.hasLocalChanges;
  }

  /// Per-category counts as a one-liner; `null` means the category was not part
  /// of that generation.
  function generationCounts(gen: GenerationMetaDto): string {
    const parts: string[] = [];
    if (gen.hosts !== null) parts.push(`${gen.hosts} host(s)`);
    if (gen.settings !== null) parts.push(gen.settings > 0 ? 'settings' : 'no settings');
    if (gen.vaultRefs !== null) parts.push(`${gen.vaultRefs} vault ref(s)`);
    return parts.length > 0 ? parts.join(', ') : 'empty generation';
  }

  async function loadHistory(): Promise<void> {
    historyError = null;
    try {
      historyGenerations = await listSyncHistory();
    } catch (e) {
      historyError = message(e);
    }
  }

  /// Issue 292: conflict ledger refresh — a failed read stays an error note, never hides the panel.
  async function loadConflicts(): Promise<void> {
    conflictsError = null;
    try {
      syncConflicts = await listSyncConflicts();
    } catch (e) {
      conflictsError = message(e);
    }
  }

  /// Resolve explicitly: keep the winner, or promote the preserved other-device revision.
  async function runResolveConflict(entryId: string, restoreDropped: boolean): Promise<void> {
    syncBusy = true;
    conflictsError = null;
    conflictsNotice = null;
    try {
      await resolveSyncConflict(entryId, restoreDropped);
      conflictsNotice = restoreDropped
        ? "Restored the other device's revision — the next sync converges on it."
        : "Kept the current winner — the divergence is cleared.";
      await loadConflicts();
    } catch (e) {
      conflictsError = message(e);
    } finally {
      syncBusy = false;
    }
  }

  async function runHistoryPreview(generationId: string): Promise<void> {
    if (syncKey === '') {
      historyError = 'Enter the session sync key to preview a generation.';
      return;
    }
    syncBusy = true;
    historyError = null;
    historyNotice = null;
    historyPreview = null;
    restoreConfirmed = false;
    try {
      historyPreview = await previewRestore(generationId, syncKey);
      historySelectedId = generationId;
    } catch (e) {
      historyError = message(e);
      historySelectedId = null;
    } finally {
      syncBusy = false;
    }
  }

  /// Cancelling only clears the view — the backend preview wrote nothing, so
  /// local state is untouched either way (issue 106 acceptance).
  function cancelHistoryPreview(): void {
    historyPreview = null;
    historySelectedId = null;
    restoreConfirmed = false;
  }

  async function runHistoryApply(): Promise<void> {
    if (historyPreview === null || historySelectedId === null) return;
    const destructive = restoreIsDestructive(historyPreview);
    if (!restoreConfirmed) {
      historyError = 'Tick the confirmation box before applying a restore.';
      return;
    }
    syncBusy = true;
    historyError = null;
    historyNotice = null;
    try {
      const report = await applyRestore(
        historySelectedId,
        syncKey,
        destructive ? restoreConfirmed : false
      );
      historyNotice = `Restore applied — ${report.applied.length} updated, ${report.skipped.length} skipped.`;
      cancelHistoryPreview();
    } catch (e) {
      historyError = message(e);
    } finally {
      syncBusy = false;
    }
  }

  onMount(async () => {
    // Not awaited, so the update prefs never wait on it; a failed read leaves the row out.
    installedVersion().then((v) => (version = v), () => {});
    // Cloud sync: a failed read leaves just this section in an error state and
    // never hides the rest of the settings.
    loadSyncStatus().then(applySyncStatus, (e) => (syncError = message(e)));
    // Restore history (issue 106): metadata-only listing needs no key and never fails loudly.
    loadHistory();
    // Issue 292: preserved divergences listed on mount; a failed read stays quiet.
    loadConflicts();
    try {
      updateConfig = await loadUpdateConfig();
      const config = await generalConfigStore.load();
      editorSelection = config.externalEditor ?? '';
      largeFileMb = config.largeFileMb;
      promptLargeFiles = config.promptLargeFiles;
      autoUploadExternal = config.autoUploadExternal;
      osc52Enabled = config.osc52Enabled;
      persistSessions = config.persistSessions ?? false;
      setPersistEnabled(persistSessions);
      await confirmationsStore.load();
      const thresholds = await thresholdsStore.load();
      warnPercent = thresholds.warnPercent;
      critPercent = thresholds.critPercent;
    } catch (e) {
      lastError.set(message(e));
    }
  });

  // Persist the close-tab confirmation preference immediately (issue 141).
  async function toggleConfirmCloseTab(): Promise<void> {
    const current = confirmationsStore.value;
    if (!current) return;
    const next = { ...current, confirmCloseTab: !current.confirmCloseTab };
    try {
      await saveConfirmationsConfig(next);
      confirmationsStore.set(next);
    } catch (e) {
      lastError.set(message(e));
    }
  }

  // Persist the global metric thresholds (issue #53). Client-side validation mirrors
  // the core's is_valid: both in 1..=99 with warn strictly below crit.
  async function saveThresholds(): Promise<void> {
    thresholdError = null;
    const warn = Number(warnPercent);
    const crit = Number(critPercent);
    if (
      !Number.isInteger(warn) ||
      !Number.isInteger(crit) ||
      warn < 1 ||
      warn > 99 ||
      crit < 1 ||
      crit > 99 ||
      warn >= crit
    ) {
      thresholdError = 'Warning and critical must each be whole numbers between 1 and 99, with warning below critical.';
      return;
    }
    try {
      await saveThresholdConfig({ warnPercent: warn, critPercent: crit });
      thresholdsStore.set({ warnPercent: warn, critPercent: crit });
    } catch (e) {
      lastError.set(message(e));
    }
  }

  // Persist immediately; revert the optimistic flip if the write fails. Read-modify-write
  // fresh rather than from the mount-time cache: the update banner may have written a
  // `skipVersion` out-of-band, and `save_update_config` replaces the whole [update]
  // section — writing a stale copy would clobber that skip.
  async function toggleCheckOnStartup(): Promise<void> {
    if (!updateConfig) return;
    const previous = updateConfig;
    const desired = !previous.checkOnStartup;
    updateConfig = { ...previous, checkOnStartup: desired };
    try {
      const current = await loadUpdateConfig();
      const next = { ...current, checkOnStartup: desired };
      await saveUpdateConfig(next);
      updateConfig = next;
    } catch (e) {
      updateConfig = previous;
      lastError.set(message(e));
    }
  }

// Save the GUI editor preferences immediately when the user leaves the field.
async function saveGeneral() {
  const current = generalConfigStore.value;
  if (!current) return;

  const next = {
    ...current,
    externalEditor: editorSelection.trim(),
    largeFileMb,
    promptLargeFiles,
    autoUploadExternal,
    osc52Enabled,
    persistSessions,
  };

  try {
    await saveGeneralConfig(next);
    generalConfigStore.set(next);
  } catch (e) {
    lastError.set(message(e));
  }
}

  async function checkNow(): Promise<void> {
    check = { kind: 'checking' };
    try {
      const info = await checkUpdate();
      if (info) {
        offerUpdate(info); // raise the banner too
        check = { kind: 'available', version: info.version };
      } else {
        check = { kind: 'upToDate' };
      }
    } catch (e) {
      check = { kind: 'error', message: message(e) };
    }
  }

  const RIGHT_CLICK_LABELS: Record<RightClick, string> = {
    paste: 'Paste',
    copyOrPaste: 'Copy or paste',
    menu: 'Menu',
    off: 'Nothing'
  };
  const RIGHT_CLICK_HINTS: Record<RightClick, string> = {
    paste: 'Always pastes the clipboard, as in PuTTY.',
    copyOrPaste: 'Copies the selection if there is one, otherwise pastes — as in Windows Terminal.',
    menu: 'Opens a menu: Copy, Paste, Copy all, Select all.',
    off: 'Right-click does nothing in the terminal.'
  };
  // Two rows on narrow screens: the paste pair first, Menu/Nothing below it.
  const RIGHT_CLICK_GROUPS: RightClick[][] = [
    ['paste', 'copyOrPaste'],
    ['menu', 'off']
  ];

  const copyKeys = isMac ? 'Cmd+C, Ctrl+Insert' : 'Ctrl+Shift+C, Ctrl+Insert';
  const pasteKeys = isMac ? 'Cmd+V, Shift+Insert' : 'Ctrl+Shift+V, Shift+Insert';

  const seg =
    'rounded-lg px-3 py-1.5 text-sm transition focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus';
  const segState = (active: boolean): string =>
    active ? 'bg-accent text-accent-fg' : 'text-muted hover:bg-surface-inset hover:text-fg';
</script>

<section class="mx-auto min-h-full min-w-0 max-w-2xl break-words p-6 max-md:px-3 max-sm:p-3 max-[480px]:p-2 max-[320px]:p-1">
  <h1 class="mb-5 text-lg font-semibold tracking-tight">{tr('settings.heading')}</h1>

  <div class="space-y-4">
    <!-- Appearance -->
    <Surface class="p-5 max-sm:p-3 max-[480px]:p-2 max-[320px]:p-1.5">
      <h2 class="mb-3 text-sm font-semibold">{tr('settings.appearance')}</h2>
      <div class="flex min-w-0 flex-wrap items-center justify-between gap-4 max-sm:gap-2">
        <div>
          <p class="text-sm">{tr('settings.theme')}</p>
          <p class="text-xs text-muted">{tr('settings.themeHint')}</p>
        </div>
        <div class="flex max-w-full flex-wrap gap-1 rounded-xl bg-surface-inset p-1">
          <button
            type="button"
            class="{seg} {segState($theme === 'light')}"
            title={tr('settings.light')}
            aria-label={tr('settings.light')}
            aria-pressed={$theme === 'light'}
            onclick={() => theme.set('light')}
          >
            <span class="flex items-center gap-1.5">
              <span class="shrink-0"><Icon name="sun" size={14} /></span>
              <span class="max-[480px]:sr-only">{tr('settings.light')}</span>
            </span>
          </button>
          <button
            type="button"
            class="{seg} {segState($theme === 'dark')}"
            title={tr('settings.dark')}
            aria-label={tr('settings.dark')}
            aria-pressed={$theme === 'dark'}
            onclick={() => theme.set('dark')}
          >
            <span class="flex items-center gap-1.5">
              <span class="shrink-0"><Icon name="moon" size={14} /></span>
              <span class="max-[480px]:sr-only">{tr('settings.dark')}</span>
            </span>
          </button>
        </div>
      </div>
      <!-- Language (#63): manual override of browser detection, persisted to localStorage. -->
      <div class="mt-4 flex min-w-0 flex-wrap items-center justify-between gap-4 max-sm:gap-2">
        <div>
          <p class="text-sm">{tr('settings.language')}</p>
          <p class="text-xs text-muted">{tr('settings.languageHint')}</p>
        </div>
        <Select
          value={$lang}
          aria-label={tr('settings.language')}
          class="w-28 max-w-full rounded-lg bg-surface-inset px-3 py-1.5 text-sm text-fg outline-none focus-visible:ring-2 focus-visible:ring-focus max-[480px]:w-20 max-[320px]:w-16 max-[320px]:px-1.5"
          onchange={(e) => setLang((e.currentTarget as HTMLSelectElement).value as Lang)}
        >
          <option value="en">{LANG_LABELS.en}</option>
          <option value="zhCN">{LANG_LABELS.zhCN}</option>
        </Select>
      </div>
      {#if !isMobile}
        <div class="mt-4 flex min-w-0 flex-wrap items-start justify-between gap-4 border-t border-default pt-4 max-sm:gap-2">
          <div class="min-w-0 max-w-full">
            <p class="text-sm">{tr('settings.windowBackground')}</p>
            <p class="text-xs text-muted">{tr('settings.windowBackgroundHint')}</p>
          </div>
          <div class="min-w-0 max-w-full">
            <BackgroundControls
              color={windowResolved.color}
              opacity={windowResolved.opacity}
              colorLabel={tr('settings.windowBackgroundColorLabel')}
              hexLabel={tr('settings.windowBackgroundHexLabel')}
              opacityLabel={tr('settings.windowBackgroundOpacityLabel')}
              resetLabel={tr('settings.windowBackgroundReset')}
              resetDisabled={windowBackgroundIsDefault}
              onChange={changeWindowBackground}
              onReset={resetWindowBackground}
            />
          </div>
        </div>
      {/if}
      <div class="mt-4 flex min-w-0 flex-wrap items-start justify-between gap-4 border-t border-default pt-4 max-sm:gap-2">
        <div class="min-w-0 max-w-full">
          <p class="text-sm">{tr('settings.terminalBackground')}</p>
          <p class="text-xs text-muted">{tr('settings.terminalBackgroundHint')}</p>
        </div>
        <div class="min-w-0 max-w-full">
          <BackgroundControls
            color={terminalGlobalResolved.color}
            opacity={terminalGlobalResolved.opacity}
            colorLabel={tr('settings.terminalBackgroundColorLabel')}
            hexLabel={tr('settings.terminalBackgroundHexLabel')}
            opacityLabel={tr('settings.terminalBackgroundOpacityLabel')}
            resetLabel={tr('settings.terminalBackgroundReset')}
            resetDisabled={terminalBackgroundIsDefault}
            onChange={changeTerminalBackground}
            onReset={resetTerminalBackground}
          />
        </div>
      </div>
    </Surface>

    <!-- Terminal font family & size (upstream issues 121 and 156) -->
    <Surface class="p-5 max-sm:p-3 max-[480px]:p-2 max-[320px]:p-1.5">
      <div class="mb-3 flex min-w-0 flex-wrap items-center justify-between gap-4 max-sm:gap-2">
        <h2 class="text-sm font-semibold">{tr('settings.terminalFont')}</h2>
        <button
          type="button"
          class="text-xs text-muted transition hover:text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
          onclick={() => terminalFont.reset()}
        >
          {tr('settings.resetDefaults')}
        </button>
      </div>
      <div class="space-y-4">
        <div class="space-y-2">
          <div class="flex flex-wrap items-center justify-between gap-3">
            <div class="min-w-0">
              <p class="text-sm">{tr('settings.fontFamily')}</p>
              <p class="text-xs text-muted">{tr('settings.fontFamilyHint')}</p>
            </div>
            <input
              type="text"
              value={$terminalFont.fontFamily}
              placeholder={tr('settings.fontFamilyPlaceholder')}
              aria-label={tr('settings.fontFamily')}
              class="w-56 min-w-0 max-w-full rounded-lg bg-surface-inset px-3 py-1.5 font-mono text-xs text-fg outline-none focus-visible:ring-2 focus-visible:ring-focus placeholder:text-faint max-[480px]:w-full max-[320px]:px-1.5"
              onchange={(e) => terminalFont.setFontFamily((e.currentTarget as HTMLInputElement).value)}
            />
          </div>
          <div class="flex flex-wrap gap-1.5">
            {#each FONT_PRESETS as preset (preset.label)}
              <button
                type="button"
                class="max-w-full rounded-full px-2.5 py-0.5 text-xs transition max-[320px]:px-1.5 max-[320px]:text-[10px] {$terminalFont.fontFamily === preset.value
                  ? 'bg-accent text-accent-fg'
                  : 'bg-surface-inset text-muted hover:text-fg'}"
                onclick={() => terminalFont.setFontFamily(preset.value)}
              >
                {preset.label}
              </button>
            {/each}
          </div>
        </div>

        <div class="flex min-w-0 flex-wrap items-center justify-between gap-4 max-sm:gap-2">
          <div class="min-w-0">
            <p class="text-sm">{tr('settings.fontSize')}</p>
            <p class="text-xs text-muted">{tr('settings.fontSizeHint')}</p>
          </div>
          <div class="flex min-w-0 max-w-full flex-wrap items-center justify-end gap-2 max-[480px]:gap-1">
            <button
              type="button"
              aria-label={tr('settings.decreaseFontSize')}
              disabled={$terminalFont.fontSize <= MIN_TERMINAL_FONT_SIZE}
              class="grid h-7 w-7 place-items-center rounded-lg bg-surface-inset text-sm text-fg transition hover:bg-accent hover:text-accent-fg disabled:opacity-40 max-[480px]:h-6 max-[480px]:w-6"
              onclick={() => terminalFont.setFontSize($terminalFont.fontSize - 1)}
            >
              −
            </button>
            <span class="w-12 text-center font-mono text-xs font-medium tabular-nums max-[480px]:w-8 max-[320px]:w-6 max-[320px]:text-[9px]">
              {$terminalFont.fontSize} px
            </span>
            <button
              type="button"
              aria-label={tr('settings.increaseFontSize')}
              disabled={$terminalFont.fontSize >= MAX_TERMINAL_FONT_SIZE}
              class="grid h-7 w-7 place-items-center rounded-lg bg-surface-inset text-sm text-fg transition hover:bg-accent hover:text-accent-fg disabled:opacity-40 max-[480px]:h-6 max-[480px]:w-6"
              onclick={() => terminalFont.setFontSize($terminalFont.fontSize + 1)}
            >
              +
            </button>
          </div>
        </div>

        <div class="flex min-w-0 flex-wrap items-center justify-between gap-4 max-sm:gap-2">
          <div class="min-w-0">
            <p class="text-sm">{tr('settings.minCols')}</p>
            <p class="text-xs text-muted">{tr('settings.minColsHint')}</p>
          </div>
          <div
            role="radiogroup"
            aria-label={tr('settings.minCols')}
            class="inline-flex min-w-0 max-w-full flex-wrap rounded-lg bg-surface-inset p-0.5"
          >
            {#each MIN_COLS_OPTIONS as cols (cols)}
              <button
                type="button"
                role="radio"
                aria-checked={$terminalFont.minCols === cols}
                class="rounded-md px-2.5 py-1 text-xs transition max-[320px]:px-1.5 max-[320px]:text-[10px] {$terminalFont.minCols === cols
                  ? 'bg-accent text-accent-fg'
                  : 'text-muted hover:text-fg'}"
                onclick={() => terminalFont.setMinCols(cols)}
              >
                {cols === 0 ? tr('settings.minColsOff') : `${cols}`}
              </button>
            {/each}
          </div>
        </div>
      </div>
    </Surface>

    <!-- Privacy -->
    <Surface class="p-5 max-sm:p-3 max-[480px]:p-2 max-[320px]:p-1.5">
      <h2 class="mb-3 text-sm font-semibold">Privacy</h2>
      <div class="flex min-w-0 flex-wrap items-center justify-between gap-4 max-sm:gap-2">
        <div class="min-w-0">
          <p class="text-sm">Streamer mode</p>
          <p class="text-xs text-muted">
            Mask host addresses with realistic fakes, so real IPs stay off-screen while recording.
          </p>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={$streamerMode}
          aria-label="Streamer mode"
          onclick={() => streamerMode.toggle()}
          class="relative h-6 w-11 shrink-0 rounded-full transition focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus {$streamerMode
            ? 'bg-accent'
            : 'bg-surface-inset'}"
        >
          <span
            class="absolute top-0.5 h-5 w-5 rounded-full bg-surface shadow-soft transition-[left] {$streamerMode
              ? 'left-[1.375rem]'
              : 'left-0.5'}"
          ></span>
        </button>
      </div>
    </Surface>

    <!-- Terminal copy & paste: PuTTY-style by default (stores/clipboard). -->
    <Surface class="p-5 max-sm:p-3 max-[480px]:p-2 max-[320px]:p-1.5">
      <div class="mb-3 flex min-w-0 flex-wrap items-center justify-between gap-4 max-sm:gap-2">
        <h2 class="text-sm font-semibold">Copy &amp; paste</h2>
        <button
          type="button"
          class="min-w-0 max-w-full text-left text-xs text-muted transition hover:text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus max-[480px]:text-[10px]"
          onclick={() => clipboardPrefs.reset()}
        >
          Reset to PuTTY defaults
        </button>
      </div>
      <div class="space-y-4">
        {@render traySwitch(
          'Copy on select',
          'Selecting text in a terminal copies it right away — drag, double-click a word, triple-click a line.',
          $clipboardPrefs.copyOnSelect,
          true,
          () => clipboardPrefs.update({ copyOnSelect: !$clipboardPrefs.copyOnSelect })
        )}

        <div class="flex flex-col gap-2.5 border-t border-default pt-4">
          <div class="min-w-0">
            <p class="text-sm">Right-click</p>
            <p class="text-xs text-muted">{RIGHT_CLICK_HINTS[$clipboardPrefs.rightClick]}</p>
          </div>
          <div class="flex w-full flex-col gap-1 rounded-xl bg-surface-inset p-1 sm:w-fit">
            {#each RIGHT_CLICK_GROUPS as group}
              <div class="flex flex-wrap items-center gap-1">
                {#each group as option (option)}
                  <button
                    type="button"
                    class="{seg} whitespace-nowrap {segState($clipboardPrefs.rightClick === option)}"
                    aria-pressed={$clipboardPrefs.rightClick === option}
                    onclick={() => clipboardPrefs.update({ rightClick: option })}
                  >
                    {RIGHT_CLICK_LABELS[option]}
                  </button>
                {/each}
              </div>
            {/each}
          </div>
        </div>

        <div class="border-t border-default pt-4">
          {@render traySwitch(
            'Middle-click pastes',
            'Click the mouse wheel to paste the clipboard.',
            $clipboardPrefs.middleClickPaste,
            true,
            () => clipboardPrefs.update({ middleClickPaste: !$clipboardPrefs.middleClickPaste })
          )}
        </div>

        {@render traySwitch(
          'Trim trailing spaces',
          'Strip the padding at the end of each copied line.',
          $clipboardPrefs.trimTrailingWhitespace,
          true,
          () =>
            clipboardPrefs.update({ trimTrailingWhitespace: !$clipboardPrefs.trimTrailingWhitespace })
        )}

        {@render traySwitch(
          'Confirm multi-line paste',
          'Ask first when a paste contains a line break, since the shell would run it immediately.',
          $clipboardPrefs.confirmMultiLinePaste,
          true,
          () =>
            clipboardPrefs.update({ confirmMultiLinePaste: !$clipboardPrefs.confirmMultiLinePaste })
        )}

        <p class="border-t border-default pt-4 text-xs text-muted">
          Copy: {copyKeys}. Paste: {pasteKeys}. Copy all (the whole scrollback):
          {isMac ? 'Cmd+Shift+A' : 'Ctrl+Shift+A'}, or Ctrl+right-click for the menu. When a
          remote app uses the mouse (vim, tmux, htop), hold Shift to select or paste.
        </p>
      </div>
    </Surface>

    <!-- Dashboard -->
    <Surface class="p-5 max-sm:p-3 max-[480px]:p-2 max-[320px]:p-1.5">
      <h2 class="mb-3 text-sm font-semibold">Dashboard</h2>
      <div class="flex min-w-0 flex-wrap items-center justify-between gap-4 max-sm:gap-2">
        <div>
          <p class="text-sm">Auto-refresh interval</p>
          <p class="text-xs text-muted">How often the dashboard forces a metric refresh.</p>
        </div>
        <div class="flex min-w-0 max-w-full flex-wrap justify-end gap-1 rounded-xl bg-surface-inset p-1 max-[480px]:w-full max-[480px]:justify-start">
          {#each REFRESH_OPTIONS as secs (secs)}
            <button
              type="button"
              class="{seg} tabular-nums {segState($refreshInterval === secs)}"
              aria-pressed={$refreshInterval === secs}
              onclick={() => refreshInterval.set(secs)}
            >
              {formatInterval(secs)}
            </button>
          {/each}
        </div>
      </div>
      <div class="mt-4 flex min-w-0 flex-wrap items-center justify-between gap-4 border-t border-default pt-4 max-sm:gap-2">
        <div>
          <p class="text-sm">Notification auto-dismiss</p>
          <p class="text-xs text-muted">How long status-bar notifications stay visible before clearing.</p>
        </div>
        <div class="flex min-w-0 max-w-full flex-wrap justify-end gap-1 rounded-xl bg-surface-inset p-1 max-[480px]:w-full max-[480px]:justify-start">
          {#each NOTIFICATION_TIMEOUT_OPTIONS as ms (ms)}
            <button
              type="button"
              class="{seg} tabular-nums {segState($notificationTimeout === ms)}"
              aria-pressed={$notificationTimeout === ms}
              onclick={() => notificationTimeout.set(ms)}
            >
              {ms === 0 ? 'Manual' : `${ms / 1000}s`}
            </button>
          {/each}
        </div>
      </div>
    </Surface>

    <!-- Confirmations (issue 141): ask before a tab close cuts off live work. -->
    <Surface class="p-5 max-sm:p-3 max-[480px]:p-2 max-[320px]:p-1.5">
      <h2 class="mb-3 text-sm font-semibold">Confirmations</h2>
      {#if $confirmationsStore}
        {@render traySwitch(
          'Confirm before closing a tab',
          'Ask first when closing a terminal tab with a live session.',
          $confirmationsStore.confirmCloseTab,
          true,
          () => void toggleConfirmCloseTab()
        )}
      {/if}
    </Surface>

    <!-- Metric thresholds (issue #53): global warning/critical levels applied to every
         metric percentage; per-host overrides in the host's own settings still win. -->
    <Surface class="p-5 max-sm:p-3 max-[480px]:p-2 max-[320px]:p-1.5">
      <h2 class="mb-3 text-sm font-semibold">Metric Thresholds</h2>
      {#if $thresholdsStore}
        <div class="flex flex-wrap items-end gap-4">
          <div>
            <label for="threshold-warn" class="mb-1 block text-sm">Warning at</label>
            <div class="flex items-center gap-2">
              <input
                id="threshold-warn"
                type="number"
                min="1"
                max="99"
                bind:value={warnPercent}
                onchange={() => void saveThresholds()}
                class="w-24 min-w-0 max-w-full rounded-lg border border-default bg-surface px-3 py-2 text-sm max-[480px]:w-20 max-[320px]:w-16 max-[320px]:px-1.5"
              />
              <span class="text-sm text-muted">%</span>
            </div>
          </div>
          <div>
            <label for="threshold-crit" class="mb-1 block text-sm">Critical at</label>
            <div class="flex items-center gap-2">
              <input
                id="threshold-crit"
                type="number"
                min="1"
                max="99"
                bind:value={critPercent}
                onchange={() => void saveThresholds()}
                class="w-24 min-w-0 max-w-full rounded-lg border border-default bg-surface px-3 py-2 text-sm max-[480px]:w-20 max-[320px]:w-16 max-[320px]:px-1.5"
              />
              <span class="text-sm text-muted">%</span>
            </div>
          </div>
        </div>
        <p class="mt-3 text-xs text-muted">
          Applied to every metric percentage (CPU, RAM, disk, GPU). Per-host overrides still win.
        </p>
        {#if thresholdError !== null}
          <p class="mt-2 text-xs text-status-warn">{thresholdError}</p>
        {/if}
      {:else}
        <p class="text-xs text-muted">Loading metric thresholds…</p>
      {/if}
    </Surface>

    <!-- Window: the tray keeps sessions and tunnels up with no window on screen. macOS
         has no minimize event to act on, and keeps minimized windows in the Dock. -->
    <Surface class="p-5 max-sm:p-3 max-[480px]:p-2 max-[320px]:p-1.5">
      <h2 class="mb-3 text-sm font-semibold">Window</h2>
      <div class="space-y-4">
        {#if !isMac}
          {@render traySwitch(
            'Minimize to tray',
            $traySupport.available && !$traySupport.minimize
              ? 'Not on Wayland, which never tells an app its window was minimized.'
              : 'Minimizing hides the window; the tray icon brings it back.',
            $trayBehavior.minimizeToTray && $traySupport.minimize,
            $traySupport.minimize,
            () => trayBehavior.update({ minimizeToTray: !$trayBehavior.minimizeToTray })
          )}
        {/if}

        {@render traySwitch(
          isMac ? 'Close to the menu bar' : 'Close to tray',
          'Closing the window keeps ValkyrieSSH running — terminals, transfers and tunnels stay connected. Quit from the icon.',
          $trayBehavior.closeToTray && $traySupport.available,
          $traySupport.available,
          () => trayBehavior.update({ closeToTray: !$trayBehavior.closeToTray })
        )}

        {#if !$traySupport.available}
          <p class="text-xs text-status-warn">
            This desktop has no system tray, so the window closes and minimizes as usual.
          </p>
        {:else if $trayBehavior.minimizeToTray || $trayBehavior.closeToTray}
          <!-- Some desktops keep tray icons out of sight (GNOME without the AppIndicator
               extension, an overflow menu); a second launch always finds the window. -->
          <p class="text-xs text-muted">
            No icon in sight? Opening ValkyrieSSH again brings the window back.
          </p>
        {/if}
        {@render traySwitch(
          'Ask before quitting',
          'When terminals, transfers, tunnels or snippet runs are still open.',
          $confirmQuit,
          true,
          () => confirmQuit.toggle()
        )}
      </div>
    </Surface>

    <!-- File Editing -->
    <Surface class="p-5 max-sm:p-3 max-[480px]:p-2 max-[320px]:p-1.5">
      <h2 class="mb-4 text-sm font-semibold">File Editing</h2>

      {#if $generalConfigStore}
        <div class="space-y-4">
          <div class="space-y-2">
            <label for="external-editor" class="text-sm font-medium">
              External editor
            </label>

            <input
              id="external-editor"
              bind:value={editorSelection}
              onblur={saveGeneral}
              onkeydown={(e) => e.key === 'Enter' && saveGeneral()}
              placeholder="zed --wait"
              class="w-full min-w-0 max-w-full rounded-lg border border-default bg-surface px-3 py-2 font-mono text-sm max-[320px]:px-1.5"
            />

            <p class="text-xs text-muted">
              Command used for editing large remote files.
            </p>

            <p class="font-mono text-xs text-faint">
              Examples: zed --wait · code --wait · nvim · hx · fresh
            </p>
          </div>

          <div>
            <label for="large-file-threshold" class="mb-1 block text-sm">
              Large file threshold
            </label>

            <div class="flex items-center gap-2">
              <input
                id="large-file-threshold"
                type="number"
                min="1"
                max="1024"
                bind:value={largeFileMb}
                onchange={saveGeneral}
                class="w-28 min-w-0 max-w-full rounded-lg border border-default bg-surface px-3 py-2 text-sm max-[480px]:w-20 max-[320px]:w-16 max-[320px]:px-1.5"
              />
              <span class="text-sm text-muted">MB</span>
            </div>

            <div class="mt-4 space-y-4 border-t border-default pt-4">
              {@render traySwitch(
                'Prompt before downloading large remote files',
                'Confirm before a large remote file is downloaded for external editing.',
                promptLargeFiles,
                true,
                () => {
                  promptLargeFiles = !promptLargeFiles;
                  void saveGeneral();
                }
              )}

              {@render traySwitch(
                'Auto-upload after external edit',
                'Skip the confirmation dialog and upload/save automatically.',
                autoUploadExternal,
                true,
                () => {
                  autoUploadExternal = !autoUploadExternal;
                  void saveGeneral();
                }
              )}

              {@render traySwitch(
                'Allow remote apps to write the clipboard (OSC 52)',
                'Let terminal programs on the server (tmux copy mode, vim yanks, CLI agents) copy selected text to your local clipboard. Turn off to block every clipboard write from remote sessions.',
                osc52Enabled,
                true,
                () => {
                  osc52Enabled = !osc52Enabled;
                  void saveGeneral();
                }
              )}

              {@render traySwitch(
                'Remember open terminals between launches',
                'Opt-in session history: records which hosts had terminal tabs so the restore list can offer them again at next launch. Nothing reconnects automatically - restored tabs stay closed until you press Reconnect. Only host names and timestamps are stored, never secrets.',
                persistSessions,
                true,
                () => {
                  persistSessions = !persistSessions;
                  setPersistEnabled(persistSessions);
                  void saveGeneral();
                }
              )}
            </div>
          </div>
        </div>
      {:else}
        <p class="text-xs text-muted">Loading file editing preferences…</p>
      {/if}
    </Surface>

    <!-- Cloud sync (#66 phase 3): opt-in [cloud-sync] config plus a session-keyed
         preview → confirm import flow. The sync key lives in this form field only
         for the duration of a call; with background sync armed (#99) the backend keeps it in
         session memory only — never written to disk (design doc §2). -->
    <Surface class="p-5 max-sm:p-3 max-[480px]:p-2 max-[320px]:p-1.5">
      <h2 class="mb-3 text-sm font-semibold">Cloud Sync</h2>
      {#if $syncConfigWarning !== null}
        <!-- Issue 291: background-loop config-read degradation — visible until the
             backend reports recovery (warning cleared exactly once). -->
        <p class="mb-3 text-xs" role="status" aria-live="polite">{$syncConfigWarning}</p>
      {/if}
      {#if syncStatus === null}
        <p class="text-xs text-muted">Loading cloud-sync settings…</p>
      {:else}
        <div class="space-y-4">
          <div class="flex min-w-0 flex-wrap items-center justify-between gap-4 max-sm:gap-2">
            <div>
              <p class="text-sm">Enable cloud sync</p>
              <p class="text-xs text-muted">
                Sync allowlisted state (hosts, settings subset) across devices. Secrets never sync.
              </p>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={syncEnabled}
              aria-label="Enable cloud sync"
              disabled={syncBusy}
              onclick={() => {
                syncEnabled = !syncEnabled;
                void saveSyncPrefs();
              }}
              class="relative h-6 w-11 shrink-0 rounded-full transition disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus {syncEnabled
                ? 'bg-accent'
                : 'bg-surface-inset'}"
            >
              <span
                class="absolute top-0.5 h-5 w-5 rounded-full bg-surface shadow-soft transition-[left] {syncEnabled
                  ? 'left-[1.375rem]'
                  : 'left-0.5'}"
              ></span>
            </button>
          </div>

          <!-- Selective per-entry sync (#98): which allowlisted entries this machine
               pushes. Deselected entries stay local — never sealed, never sent. -->
          <div class="border-t border-default pt-4">
            <p class="mb-2 text-sm">Sync these entries</p>
            <div class="space-y-2">
              {#each entryToggles as entry (entry.id)}
                <div class="flex min-w-0 flex-wrap items-center justify-between gap-4 max-sm:gap-2">
                  <div>
                    <p class="text-sm">{entry.label}</p>
                    <p class="text-xs text-muted">{entry.hint}</p>
                  </div>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={entry.on}
                    aria-label={`Sync ${entry.label}`}
                    disabled={syncBusy || !syncEnabled}
                    onclick={() => {
                      if (entry.id === 'hosts') syncEntriesHosts = !syncEntriesHosts;
                      else if (entry.id === 'settings') syncEntriesSettings = !syncEntriesSettings;
                      else syncEntriesVaultRefs = !syncEntriesVaultRefs;
                      void saveSyncPrefs();
                    }}
                    class="relative h-6 w-11 shrink-0 rounded-full transition disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus {entry.on
                      ? 'bg-accent'
                      : 'bg-surface-inset'}"
                  >
                    <span
                      class="absolute top-0.5 h-5 w-5 rounded-full bg-surface shadow-soft transition-[left] {entry.on
                        ? 'left-[1.375rem]'
                        : 'left-0.5'}"
                    ></span>
                  </button>
                </div>
              {/each}
            </div>
          </div>

          <div class="grid gap-3 border-t border-default pt-4 sm:grid-cols-2">
            <div>
              <label for="sync-backend" class="mb-1 block text-sm">Backend</label>
              <Select
                id="sync-backend"
                bind:value={syncBackend}
                disabled={syncBusy}
                aria-label="Cloud-sync backend"
                class="w-full rounded-lg border border-default bg-surface px-3 py-2 text-sm min-w-0 max-w-full max-[320px]:px-1.5"
                onchange={() => {
                  if (syncBackend === 'valkyrie_cloud' && syncUrl.trim() === '') {
                    syncUrl = 'https://sync.valkyriessh.dev';
                  }
                  void saveSyncPrefs();
                }}
              >
                <option value="local">Local directory (offline)</option>
                <option value="webdav">WebDAV</option>
                <option value="valkyrie_cloud">Valkyrie Cloud (Zero-Knowledge)</option>
              </Select>
            </div>
            {#if syncBackend === 'webdav' || syncBackend === 'valkyrie_cloud'}
              <div>
                <label for="sync-url" class="mb-1 block text-sm">
                  {syncBackend === 'valkyrie_cloud'
                    ? 'Valkyrie Cloud URL (default: managed cloud)'
                    : 'WebDAV URL'}
                </label>
                <input
                  id="sync-url"
                  type="text"
                  bind:value={syncUrl}
                  disabled={syncBusy}
                  onchange={() => void saveSyncPrefs()}
                  placeholder={syncBackend === 'valkyrie_cloud'
                    ? 'https://sync.valkyriessh.dev'
                    : 'https://dav.example.org/valkyrie'}
                  class="w-full rounded-lg border border-default bg-surface px-3 py-2 text-sm disabled:opacity-50 min-w-0 max-w-full max-[320px]:px-1.5"
                />
              </div>
            {/if}
            {#if syncBackend === 'webdav'}
              <div>
                <label for="sync-username" class="mb-1 block text-sm">WebDAV username</label>
                <input
                  id="sync-username"
                  type="text"
                  bind:value={syncUsername}
                  disabled={syncBusy}
                  onchange={() => void saveSyncPrefs()}
                  placeholder="empty = anonymous"
                  class="w-full rounded-lg border border-default bg-surface px-3 py-2 text-sm disabled:opacity-50 min-w-0 max-w-full max-[320px]:px-1.5"
                />
              </div>
            {/if}
          </div>
          {#if syncStatus.backend === 'webdav' && syncStatus.username !== '' && !syncStatus.webdavPasswordAvailable}
            <p class="text-xs text-status-warn">
              A WebDAV username is set but VALKYRIESSH_WEBDAV_PASSWORD is not exported — start the
              app with that environment variable (the password is never stored in the config).
            </p>
          {/if}
          {#if syncBackend === 'valkyrie_cloud'}
            <div class="space-y-2 rounded-lg border border-default bg-surface-inset/40 p-3">
              <div class="flex flex-wrap items-center justify-between gap-2">
                <label for="sync-cloud-token" class="text-sm font-medium">
                  Valkyrie Cloud Token
                </label>
                <span class="text-xs {syncStatus.valkyrieCloudTokenAvailable ? 'text-status-ok' : 'text-status-warn'}">
                  {syncStatus.valkyrieCloudTokenAvailable ? 'Token active (in session memory)' : 'Not set'}
                </span>
              </div>
              <div class="flex flex-wrap items-center gap-2">
                <input
                  id="sync-cloud-token"
                  type="password"
                  bind:value={syncCloudTokenInput}
                  disabled={syncBusy}
                  placeholder="vsk_live_..."
                  class="min-w-0 flex-1 rounded-lg border border-default bg-surface px-3 py-1.5 font-mono text-xs text-fg"
                />
                <button
                  type="button"
                  disabled={syncBusy || !syncCloudTokenInput.trim()}
                  class="rounded-lg bg-accent px-3 py-1.5 text-xs font-medium text-accent-fg transition disabled:opacity-40"
                  onclick={async () => {
                    syncBusy = true;
                    try {
                      const next = await setCloudSyncToken(syncCloudTokenInput.trim());
                      applySyncStatus(next);
                      syncCloudTokenInput = '';
                      syncNotice = 'Valkyrie Cloud token saved in session memory.';
                    } catch (e) {
                      syncError = e instanceof Error ? e.message : String(e);
                    } finally {
                      syncBusy = false;
                    }
                  }}
                >
                  Save Token
                </button>
                {#if syncStatus.valkyrieCloudTokenAvailable}
                  <button
                    type="button"
                    disabled={syncBusy}
                    class="rounded-lg border border-default px-2.5 py-1.5 text-xs text-muted transition hover:text-fg disabled:opacity-40"
                    onclick={async () => {
                      syncBusy = true;
                      try {
                        const next = await setCloudSyncToken('');
                        applySyncStatus(next);
                        syncNotice = 'Valkyrie Cloud session token cleared.';
                      } catch (e) {
                        syncError = e instanceof Error ? e.message : String(e);
                      } finally {
                        syncBusy = false;
                      }
                    }}
                  >
                    Clear
                  </button>
                {/if}
              </div>
              <p class="text-xs text-muted">
                Held in memory only (never written to config.toml). You can also set
                <code>VALKYRIESSH_CLOUD_TOKEN</code> in the environment.
              </p>
            </div>
          {/if}

          <!-- Periodic sync (issues 99, 169): opt-in periodic push of this device's selected
               entries. Desktop: an in-process timer that pauses while minimized. Android:
               OS-scheduled WorkManager rounds that survive leaving the app, process death
               and reboots (shipped under issues 169/172). Imports always stay manual
               (preview → confirm). -->
          <div class="border-t border-default pt-4">
            <div class="flex min-w-0 flex-wrap items-center justify-between gap-4 max-sm:gap-2">
              <div>
                <p class="text-sm">Periodic sync</p>
                <p class="text-xs text-muted">
                  Pushes this device's selected entries every N minutes. Android (issue
                  169 remainder): scheduled by the OS (WorkManager) — rounds survive leaving
                  the app, process death and reboots, fire when a network is available,
                  never faster than every 15 minutes; imports always stay manual
                  (preview → confirm). Desktop: an in-process timer that pauses while
                  minimized. Rounds need the session key — see the opt-in below for
                  keeping it across restarts on Android.
                </p>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={bgSync}
                aria-label="Periodic sync"
                disabled={syncBusy || !syncEnabled}
                onclick={() => {
                  bgSync = !bgSync;
                  void saveSyncPrefs();
                }}
                class="relative h-6 w-11 shrink-0 rounded-full transition disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus {bgSync ? 'bg-accent' : 'bg-surface-inset'}"
              >
                <span class="absolute top-0.5 h-5 w-5 rounded-full bg-surface shadow-soft transition-[left] {bgSync ? 'left-[1.375rem]' : 'left-0.5'}"></span>
              </button>
            </div>
            <div class="mt-3 flex items-center gap-2">
              <label for="sync-interval" class="text-sm">Every</label>
              <input
                id="sync-interval"
                type="number"
                min={5}
                max={10080}
                step={5}
                value={bgIntervalMins}
                disabled={syncBusy || !syncEnabled || !bgSync}
                onchange={(e) => {
                  const n = parseInt(e.currentTarget.value, 10);
                  if (Number.isFinite(n)) bgIntervalMins = Math.min(10_080, Math.max(5, n));
                  void saveSyncPrefs();
                }}
                class="w-24 min-w-0 max-w-full rounded-lg border border-default bg-surface px-3 py-2 text-sm disabled:opacity-50 max-[480px]:w-16 max-[320px]:px-1.5"
              />
              <span class="text-xs text-muted">minutes (5–10080)</span>
            </div>
            {#if bgSync && syncEnabled}
              <p class="mt-2 text-xs text-status-warn">
                Android runs this through the OS scheduler (WorkManager): rounds survive
                leaving the app, process death and reboots — network-gated, with a 15-minute
                floor; the worker self-throttles to your cadence. Rounds need the session key:
                enter it once below, then enable &ldquo;keep the session key&rdquo; so they keep
                sealing across restarts (Keystore-backed, this device only). Without it every
                round skips and asks for the passphrase again.
              </p>
            {/if}
            <label class="mt-2 flex items-start gap-3 cursor-pointer">
              <input
                type="checkbox"
                checked={persistedKey}
                disabled={syncBusy || !syncEnabled || !bgSync}
                onchange={(e) => {
                  persistedKey = e.currentTarget.checked;
                  void toggleKeyPersistence();
                }}
                class="mt-1"
              />
              <span>
                <span class="block text-sm">Keep the session key on this device</span>
                <span class="text-xs text-muted">
                  Opt-in (issue 182): seals the entered key in Android's Keystore-backed store so background sync
                  survives restarts. Off by default; turning it off deletes the stored key. Desktop never seals
                  anything — the session-bounded rule stands.
                </span>
              </span>
            </label>
          </div>

          <div class="space-y-3 border-t border-default pt-4">
            <div>
              <label for="sync-key" class="mb-1 block text-sm">Session sync key</label>
              <input
                id="sync-key"
                type="password"
                autocomplete="off"
                bind:value={syncKey}
                placeholder="Entered per call — held in memory only"
                class="w-full rounded-lg border border-default bg-surface px-3 py-2 text-sm min-w-0 max-w-full max-[320px]:px-1.5"
              />
              <p class="mt-1 text-xs text-muted">
                Must be the same phrase on every device — blobs are sealed with it, so a different key on another
                device makes its imports undecryptable. It is entered per call and never stored (Android: unless
                you enable &ldquo;keep the session key&rdquo; above).
              </p>
            </div>
            <div class="flex flex-wrap gap-2">
              <button
                type="button"
                class="inline-flex max-w-full shrink-0 items-center gap-1.5 rounded-full border border-strong px-4 py-1.5 text-sm text-fg transition hover:bg-accent hover:text-accent-fg disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus max-[480px]:px-2 max-[480px]:py-1 max-[480px]:text-xs max-[320px]:px-1.5 max-[320px]:gap-1"
                disabled={syncBusy || !syncEnabled}
                onclick={runSyncPreview}
              >
                Preview import from cloud
              </button>
              <button
                type="button"
                class="inline-flex max-w-full shrink-0 items-center gap-1.5 rounded-full border border-strong px-4 py-1.5 text-sm text-fg transition hover:bg-accent hover:text-accent-fg disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus max-[480px]:px-2 max-[480px]:py-1 max-[480px]:text-xs max-[320px]:px-1.5 max-[320px]:gap-1"
                disabled={syncBusy || !syncEnabled}
                onclick={runSyncPush}
              >
                Save this device to cloud
              </button>
              <button
                type="button"
                class="inline-flex shrink-0 items-center gap-1.5 rounded-full border border-strong px-4 py-1.5 text-sm text-fg transition hover:bg-accent hover:text-accent-fg disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
                disabled={syncBusy || !syncEnabled}
                onclick={runPushPreview}
              >
                Preview push
              </button>
              {#if syncPreviewResult !== null}
                <button
                  type="button"
                  class="inline-flex max-w-full shrink-0 items-center gap-1.5 rounded-full border border-strong px-4 py-1.5 text-sm text-fg transition hover:bg-accent hover:text-accent-fg disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus max-[480px]:px-2 max-[480px]:py-1 max-[480px]:text-xs max-[320px]:px-1.5 max-[320px]:gap-1"
                  disabled={syncBusy}
                  onclick={runSyncApply}
                >
                  {syncPreviewResult.conflictCount > 0 ? 'Apply import (confirm overwrite)' : 'Apply import'}
                </button>
              {/if}
              {#if syncPreviewResult !== null && syncPreviewResult.conflictCount > 0}
              <button
                  type="button"
                  class="inline-flex shrink-0 items-center gap-1.5 rounded-full border border-strong px-4 py-1.5 text-sm text-fg transition hover:bg-accent hover:text-accent-fg disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
                  disabled={syncBusy || !syncEnabled}
                  onclick={runForceImport}
                >
                  Overwrite local with server copy
                </button>
              {/if}
              {#if pushPreview !== null}
                <button
                  type="button"
                  class="inline-flex shrink-0 items-center gap-1.5 rounded-full border border-strong px-4 py-1.5 text-sm text-fg transition hover:bg-accent hover:text-accent-fg disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
                  disabled={syncBusy || !pushAllChecked}
                  onclick={runPushApply}
                >
                  {pushPreview.conflictCount > 0
                    ? `Confirm push (overwrite ${pushPreview.conflictCount})`
                    : 'Confirm push'}
                </button>
              {/if}
              <button
                type="button"
                class="inline-flex shrink-0 items-center gap-1.5 rounded-full border border-strong px-4 py-1.5 text-sm text-fg transition hover:bg-accent hover:text-accent-fg disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
                disabled={syncBusy}
                onclick={runClearLocal}
              >
                Clear local sync data
              </button>
            </div>
            <!-- Direction-explicit helper copy: the two verbs read almost identically at a glance,
                 and on a phone a silently-disabled button or a slow round looks like "nothing happened". -->
            <p class="text-xs text-muted">
              “Preview import from cloud” fetches what your cloud stores and lists exactly what would
              change on this device — nothing is written until you press “Apply import”. “Save this
              device to cloud” uploads this device’s selected entries (hosts, settings) right away.
              “Preview push” lists exactly what an upload would change remotely — nothing is written
              until you press “Confirm push”.
            </p>
            {#if !syncEnabled}
              <p class="text-xs text-status-warn">
                Cloud sync is disabled — enable the toggle above first; these buttons stay inactive
                until then.
              </p>
            {/if}
            {#if syncBusy}
              <p class="text-xs text-muted">Working…</p>
            {/if}
            {#if syncPreviewResult !== null}
              {#if syncPreviewResult.changes.length > 0}
                <p class="text-sm font-medium">
                  {syncPreviewResult.changes.length} change(s) from your cloud to review below —
                  press “Apply import” to bring them onto this device.
                </p>
              {/if}
              <ul class="space-y-1 text-xs">
                {#each syncPreviewResult.changes as change (change.entryId)}
                  <li class="flex items-start gap-2">
                    <span class="shrink-0 font-mono text-muted">{change.entryId}</span>
                    <span class={change.isConflict ? 'text-status-warn' : 'text-muted'}>{change.summary}</span>
                  </li>
                {/each}
              </ul>
              {#if syncPreviewResult.skippedEntries.length > 0}
                <p class="text-xs text-muted">
                  Syncing {syncPreviewResult.selectedEntries.join(', ')} — skipped per your
                  selective-sync settings: {syncPreviewResult.skippedEntries.join(', ')} (kept remote-only).
                </p>
              {/if}
              {#if syncPreviewResult.conflictCount > 0}
                <p class="text-xs text-status-warn">
                  {syncPreviewResult.conflictCount} conflict(s) — local copies were edited since the last
                  sync; Apply overwrites them after your confirmation.
                </p>
              {:else if !syncPreviewResult.hasLocalChanges}
                <p class="text-xs text-muted">Nothing to import — local state already matches.</p>
              {/if}
            {/if}
            {#if pushPreview !== null}
              <div class="space-y-2 rounded-lg border border-default p-3">
                <p class="text-sm">
                  Push preview — target <span class="font-mono">{pushPreview.target.backend}</span>
                  {pushPreview.target.url === '' ? '' : ` (${pushPreview.target.url})`} as{' '}
                  {pushPreview.target.username}.
                </p>
                {#if pushPreview.changes.length > 0}
                  <p class="text-xs text-muted">
                    {pushPreview.changes.length} outgoing change(s) — check each one to arm Confirm;
                    the backend pushes exactly this previewed plan.
                  </p>
                  <ul class="space-y-1 text-xs">
                    {#each pushPreview.changes as change (change.entryId)}
                      <li class="flex items-start gap-2">
                        <input type="checkbox" class="mt-0.5" bind:checked={pushChecked[change.entryId]} />
                        <span class="shrink-0 font-mono text-muted">{change.entryId}</span>
                        <span class={change.isConflict ? 'text-status-warn' : 'text-muted'}>{change.summary}</span>
                      </li>
                    {/each}
                  </ul>
                {:else}
                  <p class="text-xs text-muted">Nothing to push — every selected entry is already up to date in the cloud.</p>
                {/if}
                {#if pushPreview.skippedEntries.length > 0}
                  <p class="text-xs text-muted">
                    Pushing {pushPreview.selectedEntries.join(', ')} — skipped per your selective-sync
                    settings: {pushPreview.skippedEntries.join(', ')}.
                  </p>
                {/if}
                {#if pushPreview.conflictCount > 0}
                  <p class="text-xs text-status-warn">
                    {pushPreview.conflictCount} entr(ies) were updated on another device since this device
                    last published — Confirm replaces the remote copies after your confirmation.
                  </p>
                {:else if pushPreview.changes.length > 0 && !pushAllChecked}
                  <p class="text-xs text-status-warn">Confirm stays disabled until every listed change is checked.</p>
                {/if}
              </div>
            {/if}
            {#if syncError !== null}
              <p class="text-xs text-status-warn">{syncError}</p>
            {/if}
            {#if syncNotice !== null}
              <p class="text-xs text-muted">{syncNotice}</p>
            {/if}
            {#if syncWarning !== null}
              <p class="text-xs text-status-warn">{syncWarning}</p>
            {/if}
          </div>

          <div class="space-y-3 border-t border-default pt-4">
            <div class="flex min-w-0 flex-wrap items-center justify-between gap-2 max-sm:gap-1">
              <h3 class="text-sm font-medium">Restore history</h3>
              <button
                type="button"
                class="inline-flex max-w-full shrink-0 items-center gap-1.5 rounded-full border border-strong px-4 py-1.5 text-sm text-fg transition hover:bg-accent hover:text-accent-fg disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus max-[480px]:px-2 max-[480px]:py-1 max-[480px]:text-xs max-[320px]:px-1.5 max-[320px]:gap-1"
                disabled={syncBusy}
                onclick={loadHistory}
              >
                Refresh
              </button>
            </div>
            {#if historyGenerations === null}
              <p class="text-xs text-muted">Loading restore points…</p>
            {:else if historyGenerations.length === 0}
              <p class="text-xs text-muted">No restore points yet — one is sealed after each successful push.</p>
            {:else}
              <ul class="space-y-1">
                {#each historyGenerations as gen (gen.generationId)}
                  <li class="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-default px-3 py-2">
                    <span class="text-sm tabular-nums">{new Date(gen.createdAtMs).toLocaleString()}</span>
                    <span class="text-xs text-muted">{generationCounts(gen)}</span>
                    <button
                      type="button"
                      class="inline-flex max-w-full shrink-0 items-center gap-1.5 rounded-full border border-strong px-4 py-1.5 text-sm text-fg transition hover:bg-accent hover:text-accent-fg disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus max-[480px]:px-2 max-[480px]:py-1 max-[480px]:text-xs max-[320px]:px-1.5 max-[320px]:gap-1"
                      disabled={syncBusy}
                      onclick={() => runHistoryPreview(gen.generationId)}
                    >
                      Preview
                    </button>
                  </li>
                {/each}
              </ul>
            {/if}
            {#if historyPreview !== null && historySelectedId !== null}
              <div class="space-y-2 rounded-lg border border-default p-3">
                <p class="text-sm">Restore preview — generation <span class="font-mono">{historySelectedId}</span></p>
                <ul class="space-y-1 text-xs">
                  {#each historyPreview.changes as change (change.entryId)}
                    <li class="flex items-start gap-2">
                      <span class="shrink-0 font-mono text-muted">{change.entryId}</span>
                      <span class={change.isConflict ? 'text-status-warn' : 'text-muted'}>{change.summary}</span>
                    </li>
                  {/each}
                </ul>
                {#if restoreIsDestructive(historyPreview)}
                  <p class="text-xs text-status-warn">
                    This restore would remove or overwrite local entries ({historyPreview.conflictCount} conflict(s)).
                    Local files that drifted since the last sync are treated as conflicts — nothing is
                    overwritten before you confirm below.
                  </p>
                {/if}
                <label class="flex items-start gap-2 text-xs">
                  <input type="checkbox" bind:checked={restoreConfirmed} />
                  I understand applying this restore changes my local synced entries now; drifted local
                  copies will be overwritten or removed.
                </label>
                <div class="flex flex-wrap gap-2">
                  <button
                    type="button"
                    class="inline-flex max-w-full shrink-0 items-center gap-1.5 rounded-full border border-strong px-4 py-1.5 text-sm text-fg transition hover:bg-accent hover:text-accent-fg disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus max-[480px]:px-2 max-[480px]:py-1 max-[480px]:text-xs max-[320px]:px-1.5 max-[320px]:gap-1"
                    disabled={syncBusy || !restoreConfirmed}
                    onclick={runHistoryApply}
                  >
                    Apply restore
                  </button>
                  <button
                    type="button"
                    class="inline-flex max-w-full shrink-0 items-center gap-1.5 rounded-full border border-strong px-4 py-1.5 text-sm text-fg transition hover:bg-accent hover:text-accent-fg disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus max-[480px]:px-2 max-[480px]:py-1 max-[480px]:text-xs max-[320px]:px-1.5 max-[320px]:gap-1"
                    onclick={cancelHistoryPreview}
                  >
                    Cancel
                  </button>
                </div>
              </div>
            {/if}
            {#if historyError !== null}
              <p class="text-xs text-status-warn">{historyError}</p>
            {/if}
            {#if historyNotice !== null}
              <p class="text-xs text-muted">{historyNotice}</p>
            {/if}
            <!-- Issue 292: conflict ledger — both sides of a concurrent edit stay
                 preserved until resolved here; a merge never discards silently. -->
            <div class="space-y-3 border-t border-default pt-4">
              <div class="flex min-w-0 flex-wrap items-center justify-between gap-2 max-sm:gap-1">
                <h3 class="text-sm font-medium">Sync conflicts</h3>
                <button
                  type="button"
                  class="inline-flex max-w-full shrink-0 items-center gap-1.5 rounded-full border border-strong px-4 py-1.5 text-sm text-fg transition hover:bg-accent hover:text-accent-fg disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus max-[480px]:px-2 max-[480px]:py-1 max-[480px]:text-xs max-[320px]:px-1.5 max-[320px]:gap-1"
                  disabled={syncBusy}
                  onclick={loadConflicts}
                >
                  Refresh
                </button>
              </div>
              {#if syncConflicts === null}
                <p class="text-xs text-muted">Loading conflicts…</p>
              {:else if syncConflicts.length === 0}
                <p class="text-xs text-muted">No unresolved conflicts — concurrent edits are preserved here until resolved.</p>
              {:else}
                <ul class="space-y-1">
                  {#each syncConflicts as c (c.id)}
                    <li class="rounded-lg border border-default px-3 py-2 space-y-1">
                      <p class="text-sm">
                        <span class="font-mono">{c.id}</span> — kept
                        <span class="font-mono">{c.keptOrigin || 'unknown device'}</span> (v{c.keptVersionMs}),
                        preserved <span class="font-mono">{c.droppedOrigin || 'unknown device'}</span> (v{c.droppedVersionMs})
                      </p>
                      <p class="text-xs text-muted">Recorded {new Date(c.recordedAtMs).toLocaleString()}. Both revisions stay recoverable until you resolve.</p>
                      <div class="flex flex-wrap gap-2">
                        <button
                          type="button"
                          class="inline-flex max-w-full shrink-0 items-center gap-1.5 rounded-full border border-strong px-4 py-1.5 text-sm text-fg transition hover:bg-accent hover:text-accent-fg disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus max-[480px]:px-2 max-[480px]:py-1 max-[480px]:text-xs max-[320px]:px-1.5 max-[320px]:gap-1"
                          disabled={syncBusy}
                          onclick={() => runResolveConflict(c.id, false)}
                        >
                          Keep current winner
                        </button>
                        <button
                          type="button"
                          class="inline-flex max-w-full shrink-0 items-center gap-1.5 rounded-full border border-strong px-4 py-1.5 text-sm text-fg transition hover:bg-accent hover:text-accent-fg disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus max-[480px]:px-2 max-[480px]:py-1 max-[480px]:text-xs max-[320px]:px-1.5 max-[320px]:gap-1"
                          disabled={syncBusy}
                          onclick={() => runResolveConflict(c.id, true)}
                        >
                          Restore other device's version
                        </button>
                      </div>
                    </li>
                  {/each}
                </ul>
              {/if}
              {#if conflictsError !== null}
                <p class="text-xs text-status-warn">{conflictsError}</p>
              {/if}
              {#if conflictsNotice !== null}
                <p class="text-xs text-muted">{conflictsNotice}</p>
              {/if}
            </div>
          </div>
        </div>
      {/if}
    </Surface>

    <!-- Updates -->
    <Surface class="p-5 max-sm:p-3 max-[480px]:p-2 max-[320px]:p-1.5">
      <h2 class="mb-3 text-sm font-semibold">Updates</h2>
      <div class="space-y-4">
        <div class="flex min-w-0 flex-wrap items-center justify-between gap-4 max-sm:gap-2">
          <div>
            <p class="text-sm">Check for updates on startup</p>
            <p class="text-xs text-muted">Look for a newer release when the app launches.</p>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={updateConfig?.checkOnStartup ?? false}
            aria-label="Check for updates on startup"
            disabled={!updateConfig}
            onclick={toggleCheckOnStartup}
            class="relative h-6 w-11 shrink-0 rounded-full transition disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus {updateConfig?.checkOnStartup
              ? 'bg-accent'
              : 'bg-surface-inset'}"
          >
            <span
              class="absolute top-0.5 h-5 w-5 rounded-full bg-surface shadow-soft transition-[left] {updateConfig?.checkOnStartup
                ? 'left-[1.375rem]'
                : 'left-0.5'}"
            ></span>
          </button>
        </div>

        <div class="flex min-w-0 flex-wrap items-center justify-between gap-4 border-t border-default pt-4 max-sm:gap-2">
          <div class="min-w-0">
            <p class="text-sm">Manual check</p>
            <p class="text-xs text-muted">
              {#if check.kind === 'checking'}Checking…
              {:else if check.kind === 'upToDate'}You're on the latest version.
              {:else if check.kind === 'available'}Version {check.version} is available.
              {:else if check.kind === 'error'}{check.message}
              {:else}Check GitHub for a newer release.
              {/if}
            </p>
          </div>
          <button
            type="button"
            class="inline-flex max-w-full shrink-0 items-center gap-1.5 rounded-full border border-strong px-4 py-1.5 text-sm text-fg transition hover:bg-accent hover:text-accent-fg disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus max-[480px]:px-2 max-[480px]:py-1 max-[480px]:text-xs max-[320px]:px-1.5 max-[320px]:gap-1"
            disabled={check.kind === 'checking'}
            onclick={checkNow}
          >
            <Icon name="refresh" size={14} />
            Check now
          </button>
        </div>
      </div>
    </Surface>

    <!-- Application-wide health + redacted support bundle, issue 294 -->
    <DiagnosticsCentre />

    <!-- About: selectable, so the version can be pasted into a bug report -->
    {#if version}
      <Surface class="p-5 max-sm:p-3 max-[480px]:p-2 max-[320px]:p-1.5">
        <h2 class="mb-3 text-sm font-semibold">About</h2>
        <div class="flex min-w-0 flex-wrap items-center justify-between gap-4 max-sm:gap-2">
          <p class="text-sm">Version</p>
          <p class="select-text text-sm tabular-nums text-muted">{version}</p>
        </div>
      </Surface>
    {/if}
  </div>
</section>

{#snippet traySwitch(
  label: string,
  hint: string,
  on: boolean,
  enabled: boolean,
  toggle: () => void
)}
  <div class="flex min-w-0 flex-wrap items-center justify-between gap-4 max-sm:gap-2">
    <div class="min-w-0">
      <p class="text-sm">{label}</p>
      <p class="text-xs text-muted">{hint}</p>
    </div>
    <button
      type="button"
      role="switch"
      aria-checked={on}
      aria-label={label}
      disabled={!enabled}
      onclick={toggle}
      class="relative h-6 w-11 shrink-0 rounded-full transition disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus {on
        ? 'bg-accent'
        : 'bg-surface-inset'}"
    >
      <span
        class="absolute top-0.5 h-5 w-5 rounded-full bg-surface shadow-soft transition-[left] {on
          ? 'left-[1.375rem]'
          : 'left-0.5'}"
      ></span>
    </button>
  </div>
{/snippet}
