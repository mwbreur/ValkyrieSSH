import { beforeEach, describe, expect, it, vi } from 'vitest';

// Fake the Tauri IPC layer so the wrapper mapping is asserted without a runtime.
// The real bindings module still loads — its event/window imports are inert outside
// Tauri, and only `invoke` is reached by the vault wrappers (commands.test pattern:
// fresh dynamic import per test so the mock factory sees initialized state).
const invoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

async function fresh() {
  vi.resetModules();
  return await import('./commands');
}

describe('vault command wrappers', () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it('vault_state maps to the vault_state command with no arguments', async () => {
    invoke.mockResolvedValue({ exists: true, unlocked: false });
    const { vaultState } = await fresh();
    await expect(vaultState()).resolves.toEqual({ exists: true, unlocked: false });
    expect(invoke).toHaveBeenCalledWith('vault_state', undefined);
  });

  it('vault_unlock passes the master under its backend parameter name', async () => {
    invoke.mockResolvedValue({ exists: true, unlocked: true });
    const { vaultUnlock } = await fresh();
    await expect(vaultUnlock('long-enough-secret')).resolves.toEqual({
      exists: true,
      unlocked: true
    });
    expect(invoke).toHaveBeenCalledWith('vault_unlock', { master: 'long-enough-secret' });
  });

  it('vault_create maps to vault_create with the master argument', async () => {
    invoke.mockResolvedValue({ exists: true, unlocked: true });
    const { vaultCreate } = await fresh();
    await vaultCreate('long-enough-secret');
    expect(invoke).toHaveBeenCalledWith('vault_create', { master: 'long-enough-secret' });
  });

  it('vault_lock and vault_decline map to their commands', async () => {
    invoke.mockResolvedValue({ exists: true, unlocked: false });
    const { vaultLock, vaultDecline } = await fresh();
    await vaultLock();
    expect(invoke).toHaveBeenCalledWith('vault_lock', undefined);
    invoke.mockResolvedValue(undefined);
    await vaultDecline();
    expect(invoke).toHaveBeenCalledWith('vault_decline', undefined);
  });

  it('a backend string rejection surfaces as an Error carrying the message', async () => {
    invoke.mockRejectedValue('master password must be at least 8 characters');
    const { vaultCreate } = await fresh();
    await expect(vaultCreate('short')).rejects.toThrow(
      'master password must be at least 8 characters'
    );
  });
});

describe('diagnostics command wrappers', () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  const report = {
    hostName: 'web-01',
    durationMs: 812,
    stages: [
      {
        stage: 'dns',
        address: null,
        outcome: { ok: true, skippedReason: null, failureLabel: null, failureHint: null },
        elapsedMs: 12,
        detail: 'resolved 2 addresses'
      }
    ],
    verdictLabel: null,
    verdictHint: null,
    rttMs: 24,
    redactedText: 'web-01: all checks passed'
  };

  it('testConnection maps to test_connection with the host name and returns the report', async () => {
    invoke.mockResolvedValue(report);
    const { testConnection } = await fresh();
    await expect(testConnection('web-01')).resolves.toEqual(report);
    expect(invoke).toHaveBeenCalledWith('test_connection', { hostName: 'web-01' });
  });

  it('quickCheck maps to quick_check and returns the address probes', async () => {
    const probes = [
      {
        address: '203.0.113.10',
        dns: { ok: true, skippedReason: null, failureLabel: null, failureHint: null },
        resolved: ['203.0.113.10'],
        tcp: { ok: false, skippedReason: null, failureLabel: 'connection-refused', failureHint: 'Is the server running?' },
        elapsedMs: 31
      }
    ];
    invoke.mockResolvedValue(probes);
    const { quickCheck } = await fresh();
    await expect(quickCheck('web-01')).resolves.toEqual(probes);
    expect(invoke).toHaveBeenCalledWith('quick_check', { hostName: 'web-01' });
  });

  it('a structured error rejection surfaces as an Error carrying the message', async () => {
    // The generated binding returns { status: "error" } for non-Error rejections;
    // the wrapper must turn that back into a thrown Error with the backend's text.
    invoke.mockRejectedValue({ message: 'Unknown host "nope"' });
    const { testConnection, quickCheck } = await fresh();
    await expect(testConnection('nope')).rejects.toThrow('Unknown host "nope"');
    await expect(quickCheck('nope')).rejects.toThrow('Unknown host "nope"');
  });
});