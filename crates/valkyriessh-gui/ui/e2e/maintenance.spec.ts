import { expect, test, type Page } from '@playwright/test';

// Issue #304 maintenance-mode UI coverage: the per-host MAINT badge, the fleet banner
// count and the "Maintenance only" filter (desktop widths; phone widths run under the
// mobile projects in mobile-layout.spec.ts). The stub mirrors the real backend: list_hosts
// replays the seeded fleet, set_maintenance flips one host's flag and echoes the refreshed
// list as `hosts-loaded` — the same event the dashboard listens for — so toggling a card
// round-trips into badge, banner and filter exactly as production drives it (§6.4).
const HOSTS = [
  { name: 'web-1', hostname: 'web-1.example.com', user: 'deploy', port: 22, tags: [], source: 'manual', hasKey: true, localForwards: [], tunnelAutostart: false, forwardAgent: false, maintenance: true },
  { name: 'db-2', hostname: 'db-2.example.com', user: 'root', port: 22, tags: [], source: 'manual', hasKey: true, localForwards: [], tunnelAutostart: false, forwardAgent: false },
  { name: 'api-1', hostname: 'api-1.example.com', user: 'deploy', port: 22, tags: [], source: 'manual', hasKey: true, localForwards: [], tunnelAutostart: false, forwardAgent: false }
];

async function boot(page: Page, seed: Array<Record<string, unknown>> = HOSTS): Promise<void> {
  await page.addInitScript(
    ({ hosts }) => {
      let cbid = 0;
      const listeners: Record<string, number[]> = {};
      const state: { hosts: Array<Record<string, unknown>> } = { hosts: hosts.map((h) => ({ ...h })) };
      const win = window as unknown as Record<string, unknown>;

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
              return Promise.resolve([...state.hosts]);
            case 'reload_hosts':
              setTimeout(() => fire('hosts-loaded', [...state.hosts]), 0);
              return Promise.resolve(null);
            case 'set_maintenance': {
              // Flip the flag and echo the refreshed fleet, as the backend does.
              const h = state.hosts.find((x) => (x as { name: string }).name === args.name);
              if (h) h.maintenance = !!args.on;
              setTimeout(() => fire('hosts-loaded', [...state.hosts]), 0);
              return Promise.resolve(null);
            }
            case 'refresh_metrics':
              return Promise.resolve(null);
            case 'list_snippets':
              return Promise.resolve([]);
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
    { hosts: seed }
  );
  await page.goto('/');
  await expect(page.getByText(String(seed[0].name), { exact: true }).first()).toBeVisible();
}

/** Opens the View options popover and returns its dialog panel. */
async function viewOptions(page: Page) {
  await page.getByRole('button', { name: 'View options' }).click();
  return page.getByRole('dialog', { name: 'View options' });
}

test('the flagged card carries the MAINT badge and the banner counts it', async ({ page }) => {
  await boot(page);

  // Only web-1 is flagged: exactly one badge, with its explanatory title.
  const badge = page.getByText('MAINT', { exact: true });
  await expect(badge).toHaveCount(1);
  await expect(page.getByTitle('Under maintenance — kept out of fleet-wide auto actions')).toBeVisible();

  // The fleet banner reports the count in the singular form.
  const banner = page.getByRole('status', { hasText: 'under maintenance' });
  await expect(banner).toContainText('1 host under maintenance');
});

test('the card toggle flips maintenance and the echo refreshes badge, banner and label', async ({ page }) => {
  await boot(page);

  // Mark db-2: pressed state flips, its label becomes an "End" action.
  const mark = page.getByRole('button', { name: 'Mark db-2 under maintenance' });
  await expect(mark).toHaveAttribute('aria-pressed', 'false');
  await mark.click();

  // The backend echo lands: two badges, plural banner, and the button now offers to end it.
  await expect(page.getByRole('button', { name: 'End maintenance for db-2' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await expect(page.getByText('MAINT', { exact: true })).toHaveCount(2);
  await expect(page.getByRole('status', { hasText: 'under maintenance' })).toContainText(
    '2 hosts under maintenance'
  );

  // Ending web-1's flag returns the count to one; its button reverts to "Mark".
  await page.getByRole('button', { name: 'End maintenance for web-1' }).click();
  await expect(page.getByText('MAINT', { exact: true })).toHaveCount(1);
  await expect(page.getByRole('status', { hasText: 'under maintenance' })).toContainText(
    '1 host under maintenance'
  );
  await expect(page.getByRole('button', { name: 'Mark web-1 under maintenance' })).toBeVisible();
});

test('Maintenance only narrows the grid to flagged hosts and survives a reload', async ({ page }) => {
  await boot(page);

  const panel = await viewOptions(page);
  const toggle = panel.getByRole('switch', { name: 'Maintenance only' });
  await expect(toggle).toHaveAttribute('aria-checked', 'false');
  await toggle.click();
  await expect(toggle).toHaveAttribute('aria-checked', 'true');

  // The grid keeps only the flagged card; the banner still counts every flagged host.
  await expect(page.getByText('web-1', { exact: true })).toBeVisible();
  await expect(page.getByText('db-2', { exact: true })).toHaveCount(0);
  await expect(page.getByText('api-1', { exact: true })).toHaveCount(0);
  await expect(page.getByRole('status', { hasText: 'under maintenance' })).toContainText(
    '1 host under maintenance'
  );

  // The preference persists across reload, and turning it off brings the fleet back.
  await page.reload();
  await expect(page.getByText('web-1', { exact: true })).toBeVisible();
  await expect(page.getByText('db-2', { exact: true })).toHaveCount(0);
  const reopened = await viewOptions(page);
  await expect(reopened.getByRole('switch', { name: 'Maintenance only' })).toHaveAttribute(
    'aria-checked',
    'true'
  );
  await reopened.getByRole('switch', { name: 'Maintenance only' }).click();
  await expect(page.getByText('db-2', { exact: true })).toBeVisible();
  await expect(page.getByText('api-1', { exact: true })).toBeVisible();
});

test('Maintenance only shows its own empty state when no host is flagged', async ({ page }) => {
  await boot(page, [HOSTS[1]]);

  const panel = await viewOptions(page);
  await panel.getByRole('switch', { name: 'Maintenance only' }).click();

  // Nothing matches: the filter's own message replaces the generic one, no banner.
  await expect(page.getByText('No hosts are under maintenance.')).toBeVisible();
  await expect(page.getByText('db-2', { exact: true })).toHaveCount(0);
  await expect(page.getByRole('status', { hasText: 'under maintenance' })).toHaveCount(0);
});