import { expect, test, type Page } from '@playwright/test';

// Issue #305 restore flow (acceptance: desktop + narrow-mobile coverage). The app runs
// against the static SPA with Tauri stubbed at __TAURI_INTERNALS__ (§6.4), like the other
// specs. With persist_sessions on, boot offers recorded hosts as a dismissible "Recent
// sessions" strip and never reconnects until a host button is pressed; closing a terminal
// tab then records its host fire-and-forget. With it off nothing is recorded: no strip,
// recent_sessions never invoked, record_session never invoked. The phone projects run
// this spec at 320-430 CSS px alongside mobile-layout.spec.ts: the strip wraps
// (flex-wrap) and every control keeps its accessible name, which the queries assert.
const HOSTS = [
  { name: 'web-1', hostname: 'web-1.example.com', user: 'deploy', port: 22, tags: [], source: 'manual', hasKey: true, localForwards: [], tunnelAutostart: false, forwardAgent: false },
  { name: 'db-2', hostname: 'db-2.example.com', user: 'root', port: 22, tags: [], source: 'manual', hasKey: true, localForwards: [], tunnelAutostart: false, forwardAgent: false }
];

async function boot(page: Page, persistSessions: boolean): Promise<void> {
  await page.addInitScript(
    ({ hosts, persistSessions }) => {
      let cbid = 0;
      const listeners: Record<string, number[]> = {};
      const win = window as unknown as Record<string, unknown>;
      win.__opened = [];

      function fire(event: string, payload: unknown): void {
        for (const id of listeners[event] ?? []) {
          const cb = win[`__cb${id}`] as ((e: unknown) => void) | undefined;
          cb?.({ event, id, payload });
        }
      }

      win.__TAURI_INTERNALS__ = {
        invoke: (cmd: string, args: Record<string, unknown>) => {
          switch (cmd) {
            case 'list_hosts':
              return Promise.resolve([...hosts]);
            case 'reload_hosts':
              setTimeout(() => fire('hosts-loaded', [...hosts]), 0);
              return Promise.resolve(null);
            case 'refresh_metrics':
              return Promise.resolve(null);
            case 'load_general_config':
              return Promise.resolve({ persistSessions });
            case 'recent_sessions':
              win.__recentCalled = true;
              return Promise.resolve(['web-1', 'db-2']);
            case 'record_session':
              ((win.__recorded ??= []) as string[]).push(args.hostName);
              return Promise.resolve(null);
            case 'terminal_open':
              win.__opened.push(args.hostName);
              return Promise.resolve(1);
            case 'plugin:event|listen': {
              const { event, handler } = args as { event: string; handler: number };
              (listeners[event] ||= []).push(handler);
              return Promise.resolve(cbid);
            }
            default:
              return Promise.resolve(null);
          }
        },
        transformCallback: (cb: unknown) => {
          const id = ++cbid;
          win[`__cb${id}`] = cb;
          return id;
        }
      };
    },
    { hosts: HOSTS, persistSessions }
  );
  await page.goto('/');
  // The strip can add a second "web-1" node once the flag is on: first() keeps boot strict-free.
  await expect(page.getByText('web-1', { exact: true }).first()).toBeVisible();
}

test('opt-in restore: the strip offers recorded hosts and opens one only on demand', async ({ page }) => {
  await boot(page, true);

  const strip = page.getByRole('group', { name: 'Recent sessions' });
  await expect(strip).toBeVisible();
  await expect(strip.getByRole('button', { name: 'Open terminal for web-1' })).toBeVisible();
  await expect(strip.getByRole('button', { name: 'Open terminal for db-2' })).toBeVisible();

  // Nothing is connected until the user chooses: no terminal has been opened yet.
  const before = await page.evaluate(() => (window as unknown as Record<string, unknown>).__opened);
  expect(before).toEqual([]);

  await strip.getByRole('button', { name: 'Open terminal for web-1' }).click();
  await expect
    .poll(() => page.evaluate(() => (window as unknown as Record<string, unknown>).__opened))
    .toContain('web-1');

  // Opening a host activates its terminal, which leaves the dashboard - the strip is
  // no longer on screen. Back at the dashboard it stays gone only via Dismiss.
});

test('dismiss clears the recent list without opening anything', async ({ page }) => {
  await boot(page, true);

  const strip = page.getByRole('group', { name: 'Recent sessions' });
  await strip.getByRole('button', { name: 'Dismiss recent sessions list' }).click();
  await expect(strip).toHaveCount(0);
  const opened = await page.evaluate(() => (window as unknown as Record<string, unknown>).__opened);
  expect(opened).toEqual([]);
});

test('flag off: no strip, and the recorded-hosts command is never invoked', async ({ page }) => {
  await boot(page, false);

  await expect(page.getByRole('group', { name: 'Recent sessions' })).toHaveCount(0);
  const called = await page.evaluate(() => (window as unknown as Record<string, unknown>).__recentCalled);
  expect(called).toBeUndefined();
});

test('opt-in record on close: a closed terminal tab records its host', async ({ page }) => {
  await boot(page, true);

  // Open from the strip, then tear the tab down: the close must remember the host.
  const strip = page.getByRole('group', { name: 'Recent sessions' });
  await strip.getByRole('button', { name: 'Open terminal for web-1' }).click();
  await expect(page.getByRole('button', { name: 'Close web-1' })).toBeVisible();
  await page.getByRole('button', { name: 'Close web-1' }).click();

  // Fire-and-forget bookkeeping lands even though the close itself already completed.
  await expect
    .poll(() => page.evaluate(() => (window as unknown as Record<string, unknown>).__recorded))
    .toContain('web-1');
});

test('flag off: closing a terminal records nothing', async ({ page }) => {
  await boot(page, false);

  // With the strip absent, open from the dashboard card's Terminal action instead.
  await page.getByTitle('Terminal on web-1').click();
  await expect(page.getByRole('button', { name: 'web-1 · terminal', exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Close web-1' }).click();

  const recorded = await page.evaluate(() => (window as unknown as Record<string, unknown>).__recorded);
  expect(recorded).toBeUndefined();
});