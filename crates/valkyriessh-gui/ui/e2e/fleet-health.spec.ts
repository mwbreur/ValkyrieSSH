import { expect, test, type Page } from '@playwright/test';

// Issue 296 slice coverage (desktop project): the fleet matrix's group-level health
// drill-down. Hosts carry group labels (issue 307 field); one scanned host is not in
// the store at all, so its row lands in the trailing Unassigned bucket. The chip row
// filters the matrix to one group's members on click and toggles back to all rows;
// the global counts row stays visible throughout (acceptance: screen-reader status
// labels alongside the existing count dots). Runs under the chromium project only —
// the narrow-mobile leg lives in mobile-layout.spec.ts, which the phone projects run.

const REPORT = {
  elapsedMs: 1500,
  results: [
    { name: 'web-1', state: 'healthy', snapshot: null, error: null },
    { name: 'db-1', state: 'critical', snapshot: null, error: null },
    { name: 'web-2', state: 'warning', snapshot: null, error: null },
    // Not a saved host — its row must fall into the Unassigned bucket.
    { name: 'ghost', state: 'unreachable', snapshot: null, error: 'connection refused' }
  ]
};

function host(name: string, group: string | null): Record<string, unknown> {
  return {
    name,
    hostname: `${name}.example.com`,
    user: 'deploy',
    port: 22,
    tags: [],
    group,
    source: 'manual',
    hasKey: true,
    localForwards: [],
    tunnelAutostart: false,
    forwardAgent: false
  };
}

async function bootFleet(page: Page): Promise<void> {
  // addInitScript serializes its fn into the page context — closure values are not
  // available there, so the seed fleet and scan report ride in as init-script args.
  await page.addInitScript(({ hosts, report }) => {
    let cbid = 0;
    const win = window;
    const listeners = {};
    win.__TAURI_INTERNALS__ = {
      metadata: {
        currentWindow: { label: 'main' },
        currentWebview: { label: 'main', windowLabel: 'main' }
      },
      invoke: (cmd, args) => {
        if (cmd === 'list_hosts') {
          return Promise.resolve(hosts);
        }
        if (cmd === 'fleet_scan_run') return Promise.resolve(report);
        if (cmd === 'reload_hosts') return Promise.resolve(null);
        if (cmd === 'load_general_config') return Promise.resolve({ persistSessions: false });
        if (cmd === 'recent_sessions') return Promise.resolve(['web-1']);
        if (cmd === 'plugin:event|listen') {
          const { event, handler } = args;
          (listeners[event] ||= []).push(handler);
          return Promise.resolve(cbid);
        }
        return Promise.resolve(null);
      },
      transformCallback: (cb) => {
        const id = ++cbid;
        win['__cb' + id] = cb;
        return id;
      },
      unregisterCallback: (id) => {
        delete win['__cb' + id];
      }
    };
  }, { hosts: [host('web-1', 'web'), host('db-1', 'db'), host('web-2', 'web')], report: REPORT });
  await page.goto('/');
  await expect(page.getByText('web-1', { exact: true }).first()).toBeVisible();
  // exact: the status-bar CSV/JSON export buttons (issue 296 slice A) also contain
  // "fleet" in their accessible names — a loose match is a strict-mode violation.
  await page.getByRole('button', { name: 'Fleet', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Fleet' })).toBeVisible();
  await page.getByRole('button', { name: 'Scan 3 hosts' }).click();
}

const fleetRegion = (page) => page.getByRole('region', { name: 'Fleet' });

test('fleet drill-down: group chips bucket the scan; totals match the global counts', async ({
  page
}) => {
  await bootFleet(page);
  const fleet = fleetRegion(page);

  // Global counts row keeps its existing aria labels (screen-reader status parity).
  await expect(fleet.getByRole('img', { name: 'healthy count' })).toBeVisible();
  await expect(fleet.getByRole('img', { name: 'critical count' })).toBeVisible();

  // One chip per bucket, Unassigned trailing (groupByLabel convention). The ghost row
  // is not a saved host, so its chip counts exactly the unknown member.
  await expect(fleet.getByRole('group', { name: 'Group health drill-down' })).toBeVisible();
  const chips = fleet.getByRole('button', { name: /^Group / });
  await expect(chips).toHaveCount(3);
  await expect(fleet.getByRole('button', { name: 'Group db: 1 host' })).toBeVisible();
  await expect(fleet.getByRole('button', { name: 'Group web: 2 hosts' })).toBeVisible();
  await expect(fleet.getByRole('button', { name: 'Group Unassigned: 1 host' })).toBeVisible();

  // The full matrix shows every scanned row.
  await expect(fleet.locator('table tbody tr')).toHaveCount(4);
});

test('fleet drill-down: a chip filters to its members and toggles back to all', async ({ page }) => {
  await bootFleet(page);
  const fleet = fleetRegion(page);

  // Clicking the web chip keeps only that group's members; aria-pressed marks the
  // active filter, and the counts row stays visible while filtered.
  const webChip = fleet.getByRole('button', { name: 'Group web: 2 hosts' });
  await webChip.click();
  await expect(webChip).toHaveAttribute('aria-pressed', 'true');
  await expect(fleet.locator('table tbody tr')).toHaveCount(2);
  // Cell-scoped: the matrix renders a desktop table AND an (CSS-hidden) mobile card
  // list in the same DOM, so a bare getByText matches both and trips strict mode.
  await expect(fleet.getByRole('cell', { name: 'web-1', exact: true })).toBeVisible();
  await expect(fleet.getByText('db-1')).toHaveCount(0);
  await expect(fleet.getByRole('img', { name: 'critical count' })).toBeVisible();

  // Clicking again toggles the filter off — every row is back.
  await webChip.click();
  await expect(fleet.locator('table tbody tr')).toHaveCount(4);
  await expect(fleet.getByRole('cell', { name: 'db-1', exact: true })).toBeVisible();
});

test('fleet drill-down: switching groups re-filters; the detail pane still opens', async ({
  page
}) => {
  await bootFleet(page);
  const fleet = fleetRegion(page);

  await fleet.getByRole('button', { name: 'Group db: 1 host' }).click();
  await expect(fleet.locator('table tbody tr')).toHaveCount(1);
  await expect(fleet.getByRole('cell', { name: 'db-1', exact: true })).toBeVisible();

  // A row click opens the per-row drill-down detail even while a filter is active.
  // Clicking the cell bubbles to the row's onclick (same surface, strict-safe).
  await fleet.getByRole('cell', { name: 'db-1', exact: true }).click();
  await expect(page.getByRole('dialog')).toBeVisible();
  await expect(page.getByRole('heading', { name: 'db-1' })).toBeVisible();

  // Closing it and moving to another group swaps the visible members.
  await page.keyboard.press('Escape');
  await fleet.getByRole('button', { name: 'Group Unassigned: 1 host' }).click();
  await expect(fleet.locator('table tbody tr')).toHaveCount(1);
  await expect(fleet.getByRole('cell', { name: 'ghost', exact: true })).toBeVisible();
});
