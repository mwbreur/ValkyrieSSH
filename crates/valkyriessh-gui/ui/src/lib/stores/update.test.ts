import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { beforeEach, describe, expect, it } from 'vitest';
import { get } from 'svelte/store';
import type { UpdateInfoDto } from '#lib/bindings';
import { availableUpdate, dismissUpdate, offerUpdate } from './update';
import { applyUpdateAvailable } from '#lib/ipc/router';

const info: UpdateInfoDto = {
  version: '1.2.0',
  url: 'https://github.com/mwbreur/ValkyrieSSH/releases/tag/v1.2.0',
  tag: 'v1.2.0',
  canSelfUpdate: true
};

describe('update banner store', () => {
  beforeEach(() => dismissUpdate());

  it('starts hidden', () => {
    expect(get(availableUpdate)).toBeNull();
  });

  it('offerUpdate shows the update; dismiss hides it', () => {
    offerUpdate(info);
    expect(get(availableUpdate)).toEqual(info);
    dismissUpdate();
    expect(get(availableUpdate)).toBeNull();
  });

  it('applyUpdateAvailable routes an update-available event into the banner', () => {
    applyUpdateAvailable({ info });
    expect(get(availableUpdate)).toEqual(info);
  });
});

// Guard that the update banner exposes both the signed in-app updater (#398)
// and the manual release-page fallback link.
describe('update banner action', () => {
  const banner = readFileSync(
    fileURLToPath(new URL('../components/UpdateBanner.svelte', import.meta.url)),
    'utf8'
  );

  it('wires the signed in-app updater and keeps the release-page fallback', () => {
    expect(banner).toMatch(/installUpdate/);
    expect(banner).toMatch(/download\(info\.url\)/);
  });
});
