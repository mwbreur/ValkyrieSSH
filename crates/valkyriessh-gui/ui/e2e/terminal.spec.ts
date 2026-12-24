import { expect, test, type Page } from '@playwright/test';

// Terminal streaming vertical (tech-gui.md §3.1). e2e runs against the static SPA with
// Tauri absent, so we stub `__TAURI_INTERNALS__` at the boundary (§6.4). The stub is
// channel-aware: `terminal_open` captures the per-session output Channel and streams a
// prompt through it (proving raw output renders); `terminal_write` echoes a canned line
// on Enter (proving input round-trips). The host-first path (a Dashboard card's `sh`,
// no picker) is the load-bearing flow the stage requires.
const HOSTS = [
  { name: 'web-1', hostname: 'web-1.example.com', user: 'deploy', port: 22, tags: ['prod'], source: 'manual', hasKey: true, localForwards: [], tunnelAutostart: false, forwardAgent: false },
  { name: 'db-1', hostname: 'db-1.example.com', user: 'root', port: 22, tags: [], source: 'manual', hasKey: false, localForwards: [], tunnelAutostart: false, forwardAgent: false, terminalBackground: { color: '#334455', opacity: 40 } }
];

async function boot(page: Page): Promise<void> {
  await page.addInitScript(
    ({ hosts }) => {
      let cbid = 0;
      const win = window as unknown as Record<string, unknown>;
      const listeners: Record<string, number[]> = {};
      // Per-channel outgoing index — the real Channel enforces message ordering.
      const chIndex: Record<number, number> = {};
      // Backend session id -> its output channel id, so terminal_write can echo.
      const sessionChannel: Record<number, number> = {};
      let nextSession = 0;

      function sendToChannel(chId: number, text: string): void {
        const cb = win[`__cb${chId}`] as ((m: unknown) => void) | undefined;
        const index = chIndex[chId] ?? 0;
        chIndex[chId] = index + 1;
        // The raw path delivers an ArrayBuffer; mirror that so xterm's Uint8Array wrap works.
        cb?.({ message: new TextEncoder().encode(text).buffer, index });
      }

      function fireEvent(event: string, payload: unknown): void {
        for (const id of listeners[event] ?? []) {
          const cb = win[`__cb${id}`] as ((e: unknown) => void) | undefined;
          cb?.({ event, id, payload });
        }
      }
      // Lets a test simulate the remote shell exiting for a given backend session id.
      win.__fireTerminalExited = (sessionId: number, hadOutput: boolean) =>
        fireEvent('terminal-exited', { sessionId, hadOutput });
      // ...and output the backend streams to it (the end line, a late chunk); `false`
      // while the session is not open yet.
      win.__sendOutput = (sessionId: number, text: string) => {
        const chId = sessionChannel[sessionId];
        if (chId == null) return false;
        sendToChannel(chId, text);
        return true;
      };

      (win as { __TAURI_INTERNALS__: unknown }).__TAURI_INTERNALS__ = {
        invoke: (cmd: string, args: Record<string, unknown>) => {
          switch (cmd) {
            case 'list_hosts':
              return Promise.resolve(hosts);
            case 'reload_hosts':
              return Promise.resolve(null);
            case 'terminal_open': {
              const chId = (args.onOutput as { id: number }).id;
              const sid = ++nextSession;
              sessionChannel[sid] = chId;
              const open = (): number => {
                // A shell prompt proves the streamed output renders + flips status to connected.
                if (!win.__silent) setTimeout(() => sendToChannel(chId, 'valkyriessh-ready> '), 0);
                return sid;
              };
              // A test can hold the open, as a slow connect does, until it calls __release.
              if (win.__holdOpen) return new Promise((resolve) => (win.__release = () => resolve(open())));
              return Promise.resolve(open());
            }
            case 'terminal_write': {
              const { sessionId, data } = args as { sessionId: number; data: number[] };
              // Every byte the shell would get, for tests that assert what a key sent.
              ((win.__writes ??= []) as number[][]).push(data);
              const chId = sessionChannel[sessionId];
              // Echo a canned result once Enter (\r == 13) arrives, so output is assertable.
              if (chId != null && data.includes(13)) {
                setTimeout(() => sendToChannel(chId, '\r\nRESULT-OK\r\n'), 0);
              }
              return Promise.resolve(null);
            }
            case 'terminal_paste':
              win.__pasted = ((win.__pasted as number | undefined) ?? 0) + 1;
              return Promise.resolve(null);
            case 'clipboard_write_text': {
              // The app copies through the native command, not navigator.clipboard;
              // record it like the webview stub does when the test provides one.
              const { text } = args as { text: string };
              const copied = (win as { __copied?: string[] }).__copied;
              if (copied) copied.push(text);
              return Promise.resolve(null);
            }
            case 'clipboard_read_text':
              // No clipboard backend under vite preview: the app must fall back to the
              // webview clipboard, then to terminal_paste — the path the paste test drives.
              return Promise.reject(new Error('clipboard backend unavailable in e2e'));
            case 'terminal_resize':
              win.__resizes = ((win.__resizes as number | undefined) ?? 0) + 1;
              return Promise.resolve(null);
            case 'terminal_close':
              return Promise.resolve(null);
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
        },
        unregisterCallback: (id: number) => {
          delete win[`__cb${id}`];
        }
      };
    },
    { hosts: HOSTS }
  );

  await page.goto('/');
  // The status-bar total confirms the app booted and `list_hosts` resolved.
  await expect(page.getByText('2 hosts')).toBeVisible();
}

test('host-first: spawn a terminal from a card, run a command, see output, then close', async ({
  page
}) => {
  await boot(page);

  // Host-first spawn — a Dashboard card's `sh`, no picker (tech-gui.md §2, §3.1).
  await page.getByTitle('Terminal on web-1').click();

  // The tab row appears and the terminal renders the streamed prompt.
  await expect(page.getByRole('button', { name: 'web-1 · terminal', exact: true })).toBeVisible();
  await expect(page.locator('.xterm')).toBeVisible();
  await expect(page.locator('.xterm-rows')).toContainText('valkyriessh-ready');

  // Run a command: focus the terminal input, type, press Enter -> canned output streams back.
  await page.locator('.xterm-helper-textarea').focus();
  await page.keyboard.type('hi');
  await page.keyboard.press('Enter');
  await expect(page.locator('.xterm-rows')).toContainText('RESULT-OK');

  // Closing the tab tears the terminal down.
  await page.getByRole('button', { name: 'Close web-1' }).click();
  await expect(page.locator('.xterm')).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'web-1 · terminal', exact: true })).toHaveCount(0);
});

test('action-first: the Terminal spawner opens the host picker, then a live terminal', async ({
  page
}) => {
  await boot(page);

  // Action-first spawn — the sidebar Terminal spawner opens the host picker (§2).
  await page.getByRole('complementary').getByRole('button', { name: 'Terminal', exact: true }).click();
  await page.getByRole('dialog').getByText('web-1', { exact: true }).click();

  await expect(page.getByRole('button', { name: 'web-1 · terminal', exact: true })).toBeVisible();
  await expect(page.locator('.xterm-rows')).toContainText('valkyriessh-ready');
});

test('dismissing the host picker hands the keyboard back to the terminal', async ({ page }) => {
  await boot(page);
  await page.getByTitle('Terminal on web-1').click();
  await expect(page.locator('.xterm-rows')).toContainText('valkyriessh-ready');
  await expect(page.locator('.xterm-helper-textarea')).toBeFocused();

  await page.getByRole('complementary').getByRole('button', { name: 'SFTP', exact: true }).click();
  await expect(page.getByRole('dialog', { name: 'Pick a host' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(page.locator('.xterm-helper-textarea')).toBeFocused();

  // Clicking the tab that is already active takes the keyboard to it as well.
  await page.getByRole('button', { name: 'web-1 · terminal', exact: true }).click();
  await expect(page.locator('.xterm-helper-textarea')).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.locator('.xterm-rows')).toContainText('RESULT-OK');
});

test('a terminal that opens under the palette leaves the keyboard to it', async ({ page }) => {
  await boot(page);
  await page.evaluate(() => ((window as unknown as Record<string, unknown>).__holdOpen = true));
  await page.getByTitle('Terminal on web-1').click();
  await page.getByTitle('Command palette (⌘K)').click();
  const query = page.getByRole('dialog', { name: 'Command palette' }).getByRole('textbox');
  await expect(query).toBeFocused();

  await page.evaluate(() => (window as unknown as { __release: () => void }).__release());
  await expect(page.locator('.xterm-rows')).toContainText('valkyriessh-ready');
  // Two frames, so the terminal's own focus pass has run.
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));

  await page.keyboard.type('db');
  await expect(query).toBeFocused();
  await expect(query).toHaveValue('db');
  expect(await page.evaluate(() => (window as unknown as { __writes?: unknown }).__writes)).toBeUndefined();
});

test('toggling the theme re-themes a live terminal (§5.1)', async ({ page }) => {
  await boot(page);
  await page.getByTitle('Terminal on web-1').click();
  await expect(page.locator('.xterm-rows')).toContainText('valkyriessh-ready');

  // TerminalView's wrapper paints the resolved background; xterm itself stays
  // transparent so an alpha background is composited only once. Walk outward from
  // .xterm past xterm's own transparent inline styles to that wrapper.
  const paintedBg = () =>
    page.evaluate(() => {
      const root = Array.from(document.querySelectorAll('.xterm')).find(
        (candidate) => candidate.getClientRects().length > 0
      ) as HTMLElement | undefined;
      let el: HTMLElement | null = root ?? null;
      while (el) {
        const inline = el.style.backgroundColor;
        if (inline && inline !== 'rgba(0, 0, 0, 0)') return getComputedStyle(el).backgroundColor;
        el = el.parentElement;
      }
      return '';
    });

  // App defaults to dark → the dark surface (#121826, terminalTheme.ts).
  await expect.poll(paintedBg).toBe('rgb(18, 24, 38)');

  // The #1 theme-regression guard: flipping the store re-themes the OPEN terminal.
  await page.getByTitle('Switch to light theme').click();
  await expect.poll(paintedBg).toBe('rgb(255, 255, 255)');
});

test('global terminal background updates a live terminal and resets', async ({ page }) => {
  await boot(page);
  await page.getByTitle('Terminal on web-1').click();
  await expect(page.locator('.xterm-rows')).toContainText('valkyriessh-ready');

  // The wrapper carries the chosen background; xterm's own layers must not paint over
  // it. xterm.css gives the legacy .xterm-viewport an opaque #000 background, which
  // would hide the wrapper everywhere except its padding.
  const xtermLayerBackgrounds = () =>
    page.evaluate(() => {
      const root = Array.from(document.querySelectorAll('.xterm')).find(
        (candidate) => candidate.getClientRects().length > 0
      );
      const bg = (selector: string) => {
        const el = root?.querySelector<HTMLElement>(selector);
        return el ? getComputedStyle(el).backgroundColor : '';
      };
      return [bg('.xterm-viewport'), bg('.xterm-scrollable-element')];
    });
  await expect.poll(xtermLayerBackgrounds).toEqual([
    'rgba(0, 0, 0, 0)',
    'rgba(0, 0, 0, 0)'
  ]);

  const terminalBg = () =>
    page.evaluate(() => {
      const root = Array.from(document.querySelectorAll('.xterm')).find(
        (candidate) => candidate.getClientRects().length > 0
      ) as HTMLElement | undefined;
      let el: HTMLElement | null = root ?? null;
      while (el) {
        const inline = el.style.backgroundColor;
        if (inline && inline !== 'rgba(0, 0, 0, 0)') return getComputedStyle(el).backgroundColor;
        el = el.parentElement;
      }
      return '';
    });

  await page.getByRole('button', { name: 'Settings' }).click();
  await page
    .getByLabel('Global terminal background colour hex value')
    .fill('#223344');
  const opacity = page.getByLabel('Global terminal background opacity');
  await opacity.evaluate((el) => {
    const input = el as HTMLInputElement;
    input.value = '50';
    input.dispatchEvent(new Event('input', { bubbles: true }));
  });

  expect(await page.evaluate(() => localStorage.getItem('valkyriessh-terminal-bg'))).toBe(
    JSON.stringify({ color: '#223344', opacity: 50 })
  );

  // Returning to the already-open terminal reflects the global setting live.
  await page.getByRole('button', { name: 'web-1 · terminal', exact: true }).click();
  await expect.poll(terminalBg).toBe('rgba(34, 51, 68, 0.5)');

  await page.getByRole('button', { name: 'Settings' }).click();
  await page.getByRole('button', { name: 'Reset terminal background' }).click();
  expect(await page.evaluate(() => localStorage.getItem('valkyriessh-terminal-bg'))).toBe(
    JSON.stringify({ color: null, opacity: 100 })
  );
  await page.getByRole('button', { name: 'web-1 · terminal', exact: true }).click();
  await expect.poll(terminalBg).toBe('rgb(18, 24, 38)');
});

test('connection default applies to new terminals; sidebar override is per-instance', async ({
  page
}) => {
  await boot(page);
  const terminalBg = () =>
    page.evaluate(() => {
      const root = Array.from(document.querySelectorAll('.xterm')).find(
        (candidate) => candidate.getClientRects().length > 0
      ) as HTMLElement | undefined;
      if (!root) return '';
      let el: HTMLElement | null = root;
      while (el) {
        const inline = el.style.backgroundColor;
        if (inline && inline !== 'rgba(0, 0, 0, 0)') return getComputedStyle(el).backgroundColor;
        el = el.parentElement;
      }
      return '';
    });

  // db-1 carries a connection default (#334455 @ 40%).
  await page.getByTitle('Terminal on db-1').click();
  await expect(page.getByRole('button', { name: 'db-1 · terminal', exact: true })).toBeVisible();
  await expect.poll(terminalBg).toBe('rgba(51, 68, 85, 0.4)');

  // A terminal on a connection without a default follows the global dark default.
  await page.getByRole('complementary').getByRole('button', { name: 'Terminal', exact: true }).click();
  await page.getByRole('dialog').getByText('web-1', { exact: true }).click();
  await expect(page.getByRole('button', { name: 'web-1 · terminal', exact: true })).toBeVisible();
  await expect.poll(terminalBg).toBe('rgb(18, 24, 38)');

  // Switch back to db-1 and override its background from its sidebar entry.
  await page.getByRole('button', { name: 'db-1 · terminal', exact: true }).click();
  await page.getByRole('button', { name: 'Terminal background for db-1' }).click();
  const popover = page.getByRole('dialog', { name: 'Terminal background for db-1' });
  await expect(popover).toBeVisible();
  await expect(popover.getByLabel('Background colour hex value')).toHaveValue('#334455');
  await popover.getByLabel('Background colour hex value').fill('#abcdef');
  await expect.poll(terminalBg).toBe('rgba(171, 205, 239, 0.4)');

  // Resetting drops back to the connection default.
  await popover.getByRole('button', { name: 'Use connection default' }).click();
  await expect.poll(terminalBg).toBe('rgba(51, 68, 85, 0.4)');

  // Set a fresh instance override, close the popover, and prove it is isolated.
  await popover.getByLabel('Background colour hex value').fill('#fedcba');
  await expect.poll(terminalBg).toBe('rgba(254, 220, 186, 0.4)');
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'web-1 · terminal', exact: true }).click();
  await expect.poll(terminalBg).toBe('rgb(18, 24, 38)');

  // Closing the overridden db-1 tab discards its override; a new tab uses the
  // connection default again.
  await page.getByRole('button', { name: 'db-1 · terminal', exact: true }).click();
  await expect.poll(terminalBg).toBe('rgba(254, 220, 186, 0.4)');
  await page.getByRole('button', { name: 'Close db-1' }).click();
  await expect(page.getByRole('button', { name: 'db-1 · terminal', exact: true })).toHaveCount(0);
  await page.getByRole('button', { name: 'Dashboard' }).click();
  await page.getByTitle('Terminal on db-1').click();
  await expect(page.getByRole('button', { name: 'db-1 · terminal', exact: true })).toBeVisible();
  await expect.poll(terminalBg).toBe('rgba(51, 68, 85, 0.4)');
});

type ExitStub = {
  __fireTerminalExited: (id: number, hadOutput: boolean) => void;
  __sendOutput: (id: number, text: string) => boolean;
  __resizes?: number;
};

const fireExited = (page: Page, id: number, hadOutput: boolean) =>
  page.evaluate(([id, hadOutput]) => {
    (window as unknown as ExitStub).__fireTerminalExited(id, hadOutput);
  }, [id, hadOutput] as const);
const sendOutput = (page: Page, id: number, text: string) =>
  page.evaluate(
    ([id, text]) => (window as unknown as ExitStub).__sendOutput(id, text),
    [id, text] as const
  );
const resizes = (page: Page) =>
  page.evaluate(() => (window as unknown as ExitStub).__resizes ?? 0);
const terminalTab = (page: Page) =>
  page.getByRole('button', { name: 'web-1 · terminal', exact: true });

// What the backend writes under a session's last output when it ends.
const END_LINE =
  '\r\n\x1b[2m[Connection closed. Press Enter to close this tab.]\x1b[0m\x1b[?25l\x1b[?9;1000;1002;1003l';

test('a remote exit before any output (terminal-exited) tears the tab down', async ({ page }) => {
  await boot(page);
  await page.getByTitle('Terminal on web-1').click();
  await expect(terminalTab(page)).toBeVisible();
  await expect(page.locator('.xterm')).toBeVisible();

  // The connection failed: the backend emits terminal-exited for session id 1, no output.
  await fireExited(page, 1, false);

  await expect(terminalTab(page)).toHaveCount(0);
  await expect(page.locator('.xterm')).toHaveCount(0);
});

// A server that refuses the shell says why, then ends the session. The tab
// keeps that message on screen until the user closes it.
test('a remote exit after output keeps the tab, takes no input, and Enter closes it', async ({
  page
}) => {
  await bootWithClipboard(page);
  // The session also left mouse reporting on, as htop or tmux would when cut off.
  await sendOutput(page, 1, '\x1b[?1000h\r\nPermission denied, please try again.');
  await sendOutput(page, 1, END_LINE);
  await fireExited(page, 1, true);

  await expect(page.locator('.xterm-rows')).toContainText('Permission denied, please try again.');
  await expect(page.locator('.xterm-rows')).toContainText('Press Enter to close this tab.');
  await expect(terminalTab(page).locator('[role="img"]')).toHaveAttribute('aria-label', 'off');

  // Nothing reaches the ended session: keys, ^C, a paste, or a resize.
  await page.locator('.xterm-helper-textarea').focus();
  await page.keyboard.type('ls');
  await page.keyboard.press('Control+C');
  await page.locator('.xterm-helper-textarea').evaluate((el) => {
    const clipboardData = new DataTransfer();
    clipboardData.setData('text/plain', 'uptime');
    el.dispatchEvent(new ClipboardEvent('paste', { clipboardData, bubbles: true, cancelable: true }));
  });
  const before = await resizes(page);
  await page.setViewportSize({ width: 900, height: 640 });
  await page.evaluate(
    () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))
  );
  expect(await resizes(page)).toBe(before);
  expect(await writes(page)).toEqual([]);

  // What the screen shows can still be copied.
  await selectPrompt(page);
  await page.keyboard.press('Control+Shift+C');
  await expect.poll(() => copied(page)).toEqual(['valkyriessh-ready>']);

  // Tab keeps the keyboard on the terminal, so Enter still closes the tab.
  await page.keyboard.press('Tab');
  await expect(page.locator('.xterm-helper-textarea')).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await expect(page.locator('.xterm-helper-textarea')).toBeFocused();

  await page.keyboard.press('Enter');
  await expect(terminalTab(page)).toHaveCount(0);
  await expect(page.locator('.xterm')).toHaveCount(0);
  expect(await writes(page)).toEqual([]);
});

// A large chunk crosses the IPC asynchronously, so the first output can land after the
// exit event: it still renders, and does not bring the tab back to life.
test('output arriving after the exit renders without reviving the tab; Esc closes it', async ({
  page
}) => {
  await page.addInitScript(() => {
    (window as unknown as { __silent: boolean }).__silent = true;
  });
  await boot(page);
  await page.getByTitle('Terminal on web-1').click();
  await expect(terminalTab(page)).toBeVisible();

  await fireExited(page, 1, true);
  await expect.poll(() => sendOutput(page, 1, 'Permission denied, please try again.')).toBe(true);

  await expect(page.locator('.xterm-rows')).toContainText('Permission denied, please try again.');
  await expect(terminalTab(page).locator('[role="img"]')).toHaveAttribute('aria-label', 'off');

  await page.locator('.xterm-helper-textarea').focus();
  await page.keyboard.press('Escape');
  await expect(terminalTab(page)).toHaveCount(0);
  expect(await writes(page)).toEqual([]);
});

// Windows and Linux copy with Ctrl+Shift+C. The Desktop Chrome device reports a Windows
// user agent, so this is the path those platforms take; the clipboard is stubbed at the
// boundary like the IPC, which also keeps parallel runs apart.
async function bootWithClipboard(page: Page): Promise<void> {
  await page.addInitScript(() => {
    const win = window as unknown as { __copied: string[] };
    win.__copied = [];
    navigator.clipboard.writeText = (text: string) => {
      win.__copied.push(text);
      return Promise.resolve();
    };
    // The app reads the native clipboard first (stubbed to fail in boot); make the
    // webview door fail too, so the backend paste path (terminal_paste) is what tests
    // observe deterministically instead of relying on headless permission behaviour.
    navigator.clipboard.readText = () => Promise.reject(new Error('clipboard denied in e2e'));
    // Isolate the keyboard copy path: with no auto-copy-on-select, `__copied` only ever
    // holds what an explicit chord (Ctrl+Shift+C) copied.
    localStorage.setItem('omnyssh-clipboard', JSON.stringify({ copyOnSelect: false }));
  });
  await boot(page);
  await page.getByTitle('Terminal on web-1').click();
  await expect(page.locator('.xterm-rows')).toContainText('valkyriessh-ready');
}

const copied = (page: Page) =>
  page.evaluate(() => (window as unknown as { __copied: string[] }).__copied);
const writes = (page: Page) =>
  page.evaluate(() => (window as unknown as { __writes?: number[][] }).__writes ?? []);
const pasted = (page: Page) =>
  page.evaluate(() => (window as unknown as { __pasted?: number }).__pasted ?? 0);

/** Double-clicks the first word of the first row, as a user selects it. */
async function selectPrompt(page: Page): Promise<void> {
  const row = (await page.locator('.xterm-rows > div').first().boundingBox())!;
  await page.mouse.dblclick(row.x + 20, row.y + row.height / 2);
}

test('Ctrl+Shift+C copies the selection and sends the shell nothing', async ({ page }) => {
  await bootWithClipboard(page);
  await selectPrompt(page);

  await page.keyboard.press('Control+Shift+C');
  await expect.poll(() => copied(page)).toEqual(['valkyriessh-ready>']);
  expect(await writes(page)).toEqual([]);

  // Bare Ctrl+C stays the interrupt, selection or not.
  await page.keyboard.press('Control+C');
  await expect.poll(() => writes(page)).toEqual([[3]]);
  expect(await copied(page)).toEqual(['valkyriessh-ready>']);

  // Ctrl+Shift+V is the webview's own paste; xterm must not turn it into ^V or a V.
  await page.keyboard.press('Control+Shift+V');
  expect(await writes(page)).toEqual([[3]]);
});

test('Ctrl+Shift+C with nothing selected copies nothing', async ({ page }) => {
  await bootWithClipboard(page);
  await page.locator('.xterm-helper-textarea').focus();

  await page.keyboard.press('Control+Shift+C');
  expect(await copied(page)).toEqual([]);
  expect(await writes(page)).toEqual([]);
});

// Right-click is the terminal's own (issue 54, upstream omnyssh #161). The clipboard
// backend and the webview clipboard both fail under e2e, so a paste here walks the
// documented fallback chain down to terminal_paste — deterministic, no permissions.
test('a plain right-click pastes through the backend paste path', async ({ page }) => {
  await bootWithClipboard(page);

  await page.locator('.xterm').click({ button: 'right' });
  await expect.poll(() => pasted(page)).toBe(1);

  // Pasting must not copy anything, and the shell gets no typed input of its own.
  expect(await copied(page)).toEqual([]);
  expect(await writes(page)).toEqual([]);
});

test('Ctrl+right-click opens the terminal menu, and its Paste item pastes', async ({ page }) => {
  await bootWithClipboard(page);

  await page.locator('.xterm').click({ button: 'right', modifiers: ['Control'] });
  const menu = page.getByRole('menu', { name: 'Terminal' });
  await expect(menu).toBeVisible();

  // The shortcut hint shares the button, so the accessible name is "Paste Ctrl+…".
  await menu.getByRole('menuitem', { name: /^Paste/ }).click();
  await expect.poll(() => pasted(page)).toBe(1);
  await expect(menu).toHaveCount(0);
});

test('with copy-or-paste set, a right-click over the selection copies it', async ({ page }) => {
  await page.addInitScript(() => {
    const win = window as unknown as { __copied: string[] };
    win.__copied = [];
    // The native clipboard reads fail in boot(), but this setting makes the
    // right-click decide on the selection alone, so no paste path is reached.
    localStorage.setItem(
      'omnyssh-clipboard',
      JSON.stringify({ copyOnSelect: false, rightClick: 'copyOrPaste' })
    );
  });
  await boot(page);
  await page.getByTitle('Terminal on web-1').click();
  await expect(page.locator('.xterm-rows')).toContainText('valkyriessh-ready');

  await selectPrompt(page);
  await page.locator('.xterm').click({ button: 'right' });

  // The selection went to the clipboard through the native write command; nothing pasted.
  await expect.poll(() => copied(page)).toEqual(['valkyriessh-ready>']);
  expect(await pasted(page)).toBe(0);
});

test('selecting text copies it at once — the PuTTY default', async ({ page }) => {
  await page.addInitScript(() => {
    // copyOnSelect defaults to true; record only what the native write command gets.
    (window as unknown as { __copied: string[] }).__copied = [];
  });
  await boot(page);
  await page.getByTitle('Terminal on web-1').click();
  await expect(page.locator('.xterm-rows')).toContainText('valkyriessh-ready');

  // The double-click selects the prompt word; releasing the mouse copies it, no chord.
  await selectPrompt(page);
  await expect.poll(() => copied(page)).toEqual(['valkyriessh-ready>']);
});

test('Ctrl+Shift+S toggles streamer mode and sends the shell no ^S', async ({ page }) => {
  await bootWithClipboard(page);
  await page.locator('.xterm-helper-textarea').focus();

  await page.keyboard.press('Control+Shift+S');
  await expect
    .poll(() => page.evaluate(() => localStorage.getItem('valkyriessh-streamer-mode')))
    .toBe('true');
  expect(await writes(page)).toEqual([]);
});

// WebKitGTK under a Russian layout reports keyCode 0 for letter keys, which is also
// what a synthetic keydown carries unless told otherwise — so this is the key event
// xterm gets there: without the fallback, Ctrl+C would send nothing at all.
test('under a non-Latin layout Ctrl+C still interrupts and Ctrl+Shift+V still pastes', async ({
  page
}) => {
  await bootWithClipboard(page);
  const press = (code: string, shiftKey: boolean, keyCode = 0) =>
    page.locator('.xterm-helper-textarea').evaluate(
      (el, init) => {
        el.dispatchEvent(new KeyboardEvent('keydown', { ...init, ctrlKey: true, bubbles: true }));
      },
      { key: '\u0441', code, shiftKey, keyCode }
    );

  await press('KeyC', false);
  await expect.poll(() => writes(page)).toEqual([[3]]);

  // Where the webview does report the key (WebView2 under the same layout), xterm
  // sends ^C itself and the fallback stays out: one ^C, not two.
  await press('KeyC', false, 67);
  await expect.poll(() => writes(page)).toEqual([[3], [3]]);

  await press('KeyV', true);
  await expect
    .poll(() => page.evaluate(() => (window as unknown as { __pasted?: number }).__pasted))
    .toBe(1);
  expect(await writes(page)).toEqual([[3], [3]]);
});

test.describe('on macOS', () => {
  test.use({
    userAgent:
      'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)'
  });

  test('Ctrl+Shift+C is left alone — Cmd+C copies there', async ({ page }) => {
    await bootWithClipboard(page);
    await selectPrompt(page);

    await page.keyboard.press('Control+Shift+C');
    expect(await copied(page)).toEqual([]);
  });
});

// ── Terminal search (#306) ───────────────────────────────────────────────────────────
// The find bar (TerminalFind.svelte) drives @xterm/addon-search over the whole buffer,
// Highlighting is xterm's own decoration layer: every match gets
// a background span in xterm's decoration-top layer, the selected one a stronger
// activeMatch colour. Decoration spans are removed on a full viewport rebuild, so
// the clear-query check resizes once before counting.
// capped at HIGHLIGHT_LIMIT matches — past that the count reads "N+" and only the
// current match stays decorated. Coverage below asserts the DOM decorations appear
// (>=1 highlight), never their exact colours, so the theme palette can move freely.

const FIND_LABEL = 'Find in terminal';

/** A live terminal on web-1 with its streamed prompt rendered. */
async function openTerminal(page: Page): Promise<void> {
  await boot(page);
  await page.getByTitle('Terminal on web-1').click();
  await expect(page.locator('.xterm-rows')).toContainText('valkyriessh-ready');
}

/** One match buried in the scrollback and one near the live edge. */
async function seedNeedles(page: Page): Promise<void> {
  await sendOutput(page, 1, 'needle-alpha\r\n');
  await sendOutput(
    page,
    1,
    Array.from({ length: 80 }, (_, i) => `filler ${i}`).join('\r\n') + '\r\n'
  );
  await sendOutput(page, 1, 'needle-beta\r\n');
}

/** Highlighted spans in xterm's decoration-top layer — one per match, all of them. The
 *  cursor cell inside .xterm-rows also carries a background style, so the selector
 *  counts row-level backgrounds minus cursor cells — never exact colours. */
const decoratedCells = (page: Page) =>
  page.evaluate(
    () =>
      document.querySelectorAll('.xterm-rows [style*="background"]:not([class*="cursor"])').length
  );

test('find highlights matches across output and scrollback, steps through them, and hands the keyboard back', async ({
  page
}) => {
  await openTerminal(page);
  await seedNeedles(page);

  // The chord opens the bar from the terminal's own key handler; nothing else in the
  // app claims Ctrl+Shift+F (collapse is Ctrl+B, palette Ctrl+K, streamer Ctrl+Shift+S).
  await page.locator('.xterm-helper-textarea').focus();
  await page.keyboard.press('Control+Shift+F');
  const bar = page.getByRole('search');
  await expect(bar).toBeVisible();
  const input = bar.getByLabel(FIND_LABEL);
  await expect(input).toBeFocused();

  // Case-insensitive by default: the lowercase query finds both needles.
  await input.fill('needle');
  await expect(bar).toContainText('1 of 2');
  // The scrollback match is highlighted and scrolled into view.
  await expect(page.locator('.xterm-rows')).toContainText('needle-alpha');
  await expect.poll(() => decoratedCells(page)).toBeGreaterThan(0);

  // Keystrokes in the bar never reach the shell, and no backend command is invoked —
  // searching over the buffer adds no load of its own.
  expect(await writes(page)).toEqual([]);

  // Step with the button, then wrap forward past the last match with Enter, and back
  // with Shift+Enter. The keyboard stays in the query throughout.
  await bar.getByRole('button', { name: 'Next match' }).click();
  await expect(bar).toContainText('2 of 2');
  await expect(page.locator('.xterm-rows')).toContainText('needle-beta');
  await page.keyboard.press('Enter');
  await expect(bar).toContainText('1 of 2');
  await page.keyboard.press('Shift+Enter');
  await expect(bar).toContainText('2 of 2');

  // Match case flips to a strict comparison: the uppercase query then finds nothing.
  const caseToggle = bar.getByRole('button', { name: 'Match case' });
  await caseToggle.click();
  await expect(caseToggle).toHaveAttribute('aria-pressed', 'true');
  await input.fill('NEEDLE');
  await expect(bar).toContainText('No results');
  // Back to the default, the same query matches again.
  await caseToggle.click();
  // An empty query drops every highlight. xterm repaints its decoration layer only on
  // a full viewport rebuild — incremental cell diffs leave disposed spans attached —
  // so resize once to force that rebuild, then assert nothing is decorated.
  await input.fill('');
  await page.setViewportSize({ width: 900, height: 640 });
  await expect.poll(() => decoratedCells(page)).toBe(0);
  // Escape closes the bar and returns the keyboard to the terminal.
  // Escape closes the bar and returns the keyboard to the terminal.
  await page.keyboard.press('Escape');
  await expect(bar).toHaveCount(0);
  await expect(page.locator('.xterm-helper-textarea')).toBeFocused();
});

test('the find bar fits and works at a narrow phone width', async ({ page }) => {
  await openTerminal(page);
  await page.setViewportSize({ width: 360, height: 740 });
  await seedNeedles(page);

  await page.locator('.xterm-helper-textarea').focus();
  await page.keyboard.press('Control+Shift+F');
  const bar = page.getByRole('search');
  await expect(bar).toBeVisible();

  // The bar stays inside the viewport at the narrowest supported width.
  const box = (await bar.boundingBox())!;
  expect(box.x).toBeGreaterThanOrEqual(0);
  expect(box.x + box.width).toBeLessThanOrEqual(360);

  await bar.getByLabel(FIND_LABEL).fill('needle');
  await expect(bar).toContainText('1 of 2');
  await bar.getByRole('button', { name: 'Next match' }).click();
  await expect(bar).toContainText('2 of 2');

  await page.keyboard.press('Escape');
  await expect(bar).toHaveCount(0);
});
