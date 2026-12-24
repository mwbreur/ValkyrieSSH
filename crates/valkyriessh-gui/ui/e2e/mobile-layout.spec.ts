import { expect, test, type Page } from '@playwright/test';

// Issue #167 phone-first shell coverage. Runs under the four mobile projects in
// playwright.config.ts (320/360/390/430 CSS px portrait); every test asserts the
// document never overflows horizontally at whatever viewport the project sets, and
// that each screen stays reachable from the auto-collapsed icon rail. Tauri is
// absent under vite preview, so `__TAURI_INTERNALS__` is stubbed at the boundary
// like the other e2e specs (§6.4) — compact stubs, enough to boot each screen.

const HOST = {
  name: 'web-1',
  hostname: 'web-1.example.com',
  user: 'deploy',
  port: 22,
  tags: [],
  source: 'manual',
  hasKey: true,
  localForwards: [],
  tunnelAutostart: false,
  forwardAgent: false
};

// `hosts` seeds the fleet; #304's maintenance coverage passes a flagged + plain pair.
async function bootDashboard(
  page: Page,
  persist = false,
  hosts: Array<Record<string, unknown>> = [HOST]
): Promise<void> {
  await page.addInitScript(
    ({ persist, hosts }) => {
      let cbid = 0;
      const win = window;
      const listeners = {};
      win.__TAURI_INTERNALS__ = {
        metadata: {
          currentWindow: { label: 'main' },
          currentWebview: { label: 'main', windowLabel: 'main' }
        },
        invoke: (cmd, args) => {
          if (cmd === 'list_hosts') return Promise.resolve([...hosts]);
          if (cmd === 'reload_hosts') return Promise.resolve(null);
          if (cmd === 'load_general_config') return Promise.resolve({ persistSessions: persist });
          if (cmd === 'recent_sessions') return Promise.resolve(['web-1']);
          if (cmd === 'plugin:event|listen') {
            const { event, handler } = args;
            (listeners[event] ||= []).push(handler);
            return Promise.resolve(cbid);
          }
          return Promise.resolve(null);
        },
        transformCallback: (cb) => { const id = ++cbid; win['__cb' + id] = cb; return id; },
        unregisterCallback: (id) => { delete win['__cb' + id]; }
      };
    },
    { persist, hosts }
  );
  await page.goto('/');
  await expect(page.getByText('web-1', { exact: true }).first()).toBeVisible();
}

async function bootSftp(page: Page): Promise<void> {
  await page.addInitScript(({ host }) => {
    let cbid = 0;
    const win = window;
    const listeners = {};
    let nextSession = 0;
    const home = '/home/user';
    function fireEvent(event, payload) {
      for (const id of listeners[event] ?? []) {
        const cb = win['__cb' + id];
        if (cb) cb({ event, id, payload });
      }
    }
    const local = {
      [home]: [
        { name: 'notes.txt', path: `${home}/notes.txt`, size: 24, isDir: false },
        { name: 'work', path: `${home}/work`, size: 0, isDir: true }
      ]
    };
    const remote = {
      '/': [
        { name: 'config.yml', path: '/config.yml', size: 64, isDir: false },
        { name: 'var', path: '/var', size: 0, isDir: true }
      ]
    };
    function withParent(fs, path) {
      const entries = fs[path] ?? [];
      if (path === '/') return entries;
      const i = path.lastIndexOf('/');
      const parent = i <= 0 ? '/' : path.slice(0, i);
      return [{ name: '..', path: parent, size: 0, isDir: true }, ...entries];
    }
    win.__TAURI_INTERNALS__ = {
      metadata: {
        currentWindow: { label: 'main' },
        currentWebview: { label: 'main', windowLabel: 'main' }
      },
      invoke: (cmd, args) => {
        if (cmd.startsWith('plugin:path')) return Promise.resolve(home);
        switch (cmd) {
          case 'list_hosts':
            return Promise.resolve([host]);
          case 'reload_hosts':
            return Promise.resolve(null);
          case 'list_local_roots':
            return Promise.resolve(['/']);
          case 'list_local_dir':
            return Promise.resolve(withParent(local, args.path));
          case 'sftp_open': {
            const sid = ++nextSession;
            setTimeout(() => fireEvent('sftp-connected', { sessionId: sid, hostName: args.hostName }), 0);
            return Promise.resolve(sid);
          }
          case 'sftp_list': {
            const { sessionId, path } = args;
            setTimeout(
              () => fireEvent('sftp-dir-listed', { sessionId, path, entries: withParent(remote, path) }),
              0
            );
            return Promise.resolve(null);
          }
          case 'plugin:event|listen': {
            const { event, handler } = args;
            (listeners[event] ||= []).push(handler);
            return Promise.resolve(cbid);
          }
          default:
            return Promise.resolve(null);
        }
      },
      transformCallback: (cb) => { const id = ++cbid; win['__cb' + id] = cb; return id; },
      unregisterCallback: (id) => { delete win['__cb' + id]; }
    };
  }, { host: HOST });
  await page.goto('/');
  await expect(page.getByText('web-1', { exact: true }).first()).toBeVisible();
}

async function bootTerminal(page: Page): Promise<void> {
  await page.addInitScript(({ host }) => {
    let cbid = 0;
    const win = window;
    let nextSession = 0;
    const sessionChannel = {};
    const listeners = {};
    function sendToChannel(chId, text) {
      const cb = win['__cb' + chId];
      if (cb) cb({ message: new TextEncoder().encode(text).buffer, index: 0 });
    }
    win.__TAURI_INTERNALS__ = {
      metadata: {
        currentWindow: { label: 'main' },
        currentWebview: { label: 'main', windowLabel: 'main' }
      },
      invoke: (cmd, args) => {
        switch (cmd) {
          case 'list_hosts':
            return Promise.resolve([host]);
          case 'reload_hosts':
            return Promise.resolve(null);
          case 'terminal_open': {
            const chId = args.onOutput.id;
            const sid = ++nextSession;
            sessionChannel[sid] = chId;
            setTimeout(() => sendToChannel(chId, 'valkyriessh-ready> '), 0);
            return Promise.resolve(sid);
          }
          case 'terminal_write':
            return Promise.resolve(null);
          case 'terminal_resize':
            return Promise.resolve(null);
          case 'terminal_close':
            return Promise.resolve(null);
          case 'plugin:event|listen': {
            const { event, handler } = args;
            (listeners[event] ||= []).push(handler);
            return Promise.resolve(cbid);
          }
          default:
            return Promise.resolve(null);
        }
      },
      transformCallback: (cb) => { const id = ++cbid; win['__cb' + id] = cb; return id; },
      unregisterCallback: (id) => { delete win['__cb' + id]; }
    };
  }, { host: HOST });
  await page.goto('/');
  await expect(page.getByText('web-1', { exact: true }).first()).toBeVisible();
}

/** #167 acceptance: the document itself never scrolls sideways at phone widths. */
async function expectNoHorizontalOverflow(page: Page): Promise<void> {
  const delta = await page.evaluate(() => ({
    doc: document.documentElement.scrollWidth - window.innerWidth,
    body: document.body.scrollWidth - window.innerWidth
  }));
  expect(delta.doc, 'document horizontal overflow').toBeLessThanOrEqual(1);
  expect(delta.body, 'body horizontal overflow').toBeLessThanOrEqual(1);
}

test('dashboard: a fresh phone install opens auto-collapsed, nothing overflows', async ({ page }) => {
  await bootDashboard(page);
  // No manual step (#167): below md the sidebar starts collapsed to the icon rail,
  // so the header affordance already reads "Expand".
  await expect(page.getByRole('button', { name: 'Expand sidebar' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Collapse sidebar' })).toHaveCount(0);
  await expectNoHorizontalOverflow(page);
});

test('maintenance (#304): badge, banner count and Maintenance only filter on a phone width', async ({
  page
}) => {
  await bootDashboard(page, false, [
    { ...HOST, name: 'web-1', maintenance: true },
    { ...HOST, name: 'db-2', hostname: 'db-2.example.com' }
  ]);
  // One badge on the flagged card; the banner counts it in the singular form.
  await expect(page.getByText('MAINT', { exact: true })).toHaveCount(1);
  await expect(page.getByRole('status', { hasText: 'under maintenance' })).toContainText(
    '1 host under maintenance'
  );
  // The filter keeps only flagged hosts; the document still never overflows (#167).
  await page.getByRole('button', { name: 'View options' }).click();
  const toggle = page
    .getByRole('dialog', { name: 'View options' })
    .getByRole('switch', { name: 'Maintenance only' });
  await expect(toggle).toHaveAttribute('aria-checked', 'false');
  await toggle.click();
  await expect(page.getByText('db-2', { exact: true })).toHaveCount(0);
  await expect(page.getByText('web-1', { exact: true })).toBeVisible();
  await expectNoHorizontalOverflow(page);
});

test('restore strip (#305): offers recorded hosts on a phone width, dismissable, no overflow', async ({ page }) => {
  await bootDashboard(page, true);
  const strip = page.getByRole('group', { name: 'Recent sessions' });
  await expect(strip).toBeVisible();
  await expect(strip.getByRole('button', { name: 'Open terminal for web-1' })).toBeVisible();
  await expectNoHorizontalOverflow(page);
  await strip.getByRole('button', { name: 'Dismiss recent sessions list' }).click();
  await expect(strip).toHaveCount(0);
});

test('settings: reachable from the collapsed rail; nothing overflows', async ({ page }) => {
  await bootDashboard(page);
  await page.getByRole('button', { name: 'Settings' }).click();
  await expect(page.getByRole('heading', { name: 'Settings' })).toBeVisible();
  await expectNoHorizontalOverflow(page);
});

test('fleet: reachable from the collapsed rail; nothing overflows', async ({ page }) => {
  await bootDashboard(page);
  // exact: the status-bar CSV/JSON export buttons also contain "fleet" in their
  // accessible names — a loose match is a strict-mode violation (issue 296 slice).
  await page.getByRole('button', { name: 'Fleet', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Fleet' })).toBeVisible();
  await expectNoHorizontalOverflow(page);
});

test('host editor: opens from the dashboard; nothing overflows', async ({ page }) => {
  await bootDashboard(page);
  await page.getByRole('button', { name: 'Add host' }).click();
  await expect(page.getByRole('heading', { name: 'Add host' })).toBeVisible();
  await expectNoHorizontalOverflow(page);
});

test('SFTP: one pane at a time via segmented tabs; overflow keeps actions reachable', async ({
  page
}) => {
  await bootSftp(page);
  await page.getByTitle('SFTP on web-1').click();

  // #167: below md the Local/Remote segmented switch replaces the dual-pane grid.
  const tabs = page.getByRole('tablist', { name: 'File browser side' });
  await expect(tabs).toBeVisible();

  // Local shows alone; the remote pane is not rendered at all.
  await expect(page.getByRole('region', { name: 'Local' })).toBeVisible();
  await expect(page.getByText('notes.txt')).toBeVisible();
  await expect(page.getByRole('region', { name: 'web-1' })).toHaveCount(0);

  // Primary action stays inline; secondary ones live in the ⋯ menu.
  await expect(page.getByRole('button', { name: 'Upload' })).toBeVisible();
  const more = page.getByRole('button', { name: /more actions/i });
  await expect(more).toHaveCount(1);
  await more.click();
  await expect(page.getByRole('menu').getByText('Sync')).toBeVisible();
  await expect(page.getByRole('menu').getByText('Folder')).toBeVisible();

  // Switching panes swaps which browser renders.
  await tabs.getByRole('tab', { name: 'web-1', exact: true }).click();
  await expect(page.getByRole('region', { name: 'web-1' })).toBeVisible();
  await expect(page.getByText('config.yml')).toBeVisible();
  await expect(page.getByRole('region', { name: 'Local' })).toHaveCount(0);
  await expectNoHorizontalOverflow(page);
});

test('terminal: renders in the phone viewport; nothing overflows', async ({ page }) => {
  await bootTerminal(page);
  await page.getByTitle('Terminal on web-1').click();
  await expect(page.locator('.xterm')).toBeVisible();
  await expectNoHorizontalOverflow(page);
});

test('fleet drill-down: group chips wrap and filter at phone widths; nothing overflows', async ({
  page
}) => {
  // Issue 296 slice on the narrow-mobile acceptance viewport: the chip row wraps
  // instead of overflowing, a chip click narrows the card list to that group's
  // members, and the counts row keeps its screen-reader labels.
  await page.addInitScript(() => {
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
          const mk = (name, group) => ({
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
          });
          return Promise.resolve([mk('web-1', 'web'), mk('db-1', 'db')]);
        }
        if (cmd === 'fleet_scan_run') {
          return Promise.resolve({
            elapsedMs: 900,
            results: [
              { name: 'web-1', state: 'healthy', snapshot: null, error: null },
              { name: 'db-1', state: 'unreachable', snapshot: null, error: 'refused' },
              // Unknown to the store — trailing Unassigned bucket.
              { name: 'ghost', state: 'cancelled', snapshot: null, error: null }
            ]
          });
        }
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
  });
  await page.goto('/');
  await expect(page.getByText('web-1', { exact: true }).first()).toBeVisible();
  await page.getByRole('button', { name: 'Fleet', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Fleet' })).toBeVisible();
  await page.getByRole('button', { name: 'Scan 2 hosts' }).click();

  const fleet = page.getByRole('region', { name: 'Fleet' });
  // The counts row keeps its accessible labels next to the new chips.
  await expect(fleet.getByRole('img', { name: 'healthy count' })).toBeVisible();
  const webChip = fleet.getByRole('button', { name: 'Group web: 1 host' });
  await expect(webChip).toBeVisible();
  await expect(fleet.getByRole('button', { name: 'Group Unassigned: 1 host' })).toBeVisible();

  // Filtering to one group leaves only its member card visible.
  await webChip.click();
  // Card-list scoped: the CSS-hidden desktop table also holds a web-1 node, so a
  // bare getByText matches both and trips strict mode at any viewport.
  const webCard = fleet.locator('ul li button', { hasText: 'web-1' });
  await expect(webCard).toHaveCount(1);
  await expect(webCard.first()).toBeVisible();
  await expect(fleet.getByText('db-1')).toHaveCount(0);
  await expect(fleet.getByText('ghost')).toHaveCount(0);
  await webChip.click();
  await expect(fleet.locator('ul li button', { hasText: 'db-1' })).toHaveCount(1);
  await expectNoHorizontalOverflow(page);
});