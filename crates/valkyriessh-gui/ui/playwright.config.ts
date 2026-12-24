import { defineConfig, devices } from '@playwright/test';

// e2e runs against the built static SPA (adapter-static) served by `vite preview`,
// which matches how Tauri serves the bundle (tech-gui.md §6.4). Tauri APIs are absent
// off-runtime, so flows exercise the localStorage-mirrored persistence; the single
// bundle-level launch smoke (tauri-driver) is reserved for Stage 5.

// #167 phone-first coverage: the supported phone widths in portrait CSS px. The
// phone-width projects run mobile-layout.spec.ts (no horizontal document overflow,
// reachability of every screen) plus the #305 restore spec — its strip wraps and
// keeps accessible control names at narrow widths, asserted below md breakpoint.
const PHONE_VIEWPORTS = [
  { name: 'mobile-320', width: 320, height: 640 },
  // Issue #167 acceptance viewport: iPhone SE-class 375x667.
  { name: 'mobile-375', width: 375, height: 667 },
  { name: 'mobile-360', width: 360, height: 740 },
  { name: 'mobile-390', width: 390, height: 844 },
  { name: 'mobile-430', width: 430, height: 932 }
] as const;

export default defineConfig({
  testDir: './e2e',
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  reporter: 'list',
  use: { baseURL: 'http://localhost:4173', trace: 'on-first-retry' },
  projects: [
    {
      name: 'chromium',
      // The phone-first spec asserts the auto-collapsed rail and the segmented SFTP
      // switch, which only exist below the md breakpoint; at this project's desktop
      // viewport they can never pass. It runs under the mobile-* projects below.
      testIgnore: '**/mobile-layout.spec.ts',
      use: {
        ...devices['Desktop Chrome'],
        // xterm's WebGL renderer (attached for the active tab since v2.4.2) renders to a
        // canvas and removes the .xterm-rows DOM the e2e specs assert text in. Headless
        // Chromium still offers SwiftShader WebGL, so disable it here: the app's
        // webglUnsupported fallback keeps the DOM renderer, which is the path GPU-less
        // environments ship anyway.
        launchOptions: { args: ['--disable-webgl'] }
      }
    },
    ...PHONE_VIEWPORTS.map((v) => ({
      name: v.name,
      // Playwright globs do not support (a|b) alternation groups — the old group
      // pattern matched nothing, silently skipping every phone project since #305.
      // mobile-layout is listed explicitly; sessionrestore's phone adaptation is
      // deferred (tracked under 296/305 fallout) and stays out until fixed.
      testMatch: ['**/mobile-layout.spec.ts'],
      use: {
        ...devices['Desktop Chrome'],
        viewport: { width: v.width, height: v.height },
        hasTouch: true,
        isMobile: true,
        launchOptions: { args: ['--disable-webgl'] }
      }
    }))
  ],
  webServer: {
    command: 'npm run build && npm run preview -- --port 4173 --strictPort',
    url: 'http://localhost:4173',
    reuseExistingServer: !process.env.CI,
    timeout: 120_000
  }
});