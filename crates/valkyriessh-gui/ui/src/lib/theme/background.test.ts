import { describe, expect, it } from 'vitest';
import {
  DEFAULT_BACKGROUND,
  clampOpacity,
  normalizeHex,
  resolveBackground,
  resolveTerminalBackground,
  resolveWindowBackground,
  rgbaFromHex,
  sanitizeBackgroundSetting,
  sanitizeCustomBackground
} from './background';

describe('background helpers', () => {
  it('defaults to following the theme at full opacity', () => {
    expect(DEFAULT_BACKGROUND).toEqual({ color: null, opacity: 100 });
  });

  it('normalizes #rgb and #rrggbb to lowercase #rrggbb', () => {
    expect(normalizeHex('#ABC')).toBe('#aabbcc');
    expect(normalizeHex('  #A1B2C3  ')).toBe('#a1b2c3');
    expect(normalizeHex('#0b0f1a')).toBe('#0b0f1a');
  });

  it('rejects malformed hex values', () => {
    for (const bad of ['#abcd', '#aabbccdd', 'aabbcc', '#12345', 'red', '', null, undefined, 42]) {
      expect(normalizeHex(bad)).toBeNull();
    }
  });

  it('clamps opacity to an integer 0..100 defaulting to 100', () => {
    expect(clampOpacity(undefined)).toBe(100);
    expect(clampOpacity(null)).toBe(100);
    expect(clampOpacity('50')).toBe(100);
    expect(clampOpacity(Number.NaN)).toBe(100);
    expect(clampOpacity(Number.POSITIVE_INFINITY)).toBe(100);
    expect(clampOpacity(-12)).toBe(0);
    expect(clampOpacity(0)).toBe(0);
    expect(clampOpacity(50.6)).toBe(51);
    expect(clampOpacity(150)).toBe(100);
  });

  it('sanitizes stored background settings field by field', () => {
    expect(sanitizeBackgroundSetting(null)).toEqual(DEFAULT_BACKGROUND);
    expect(sanitizeBackgroundSetting('garbage')).toEqual(DEFAULT_BACKGROUND);
    expect(sanitizeBackgroundSetting({ color: '#ABC', opacity: 200 })).toEqual({
      color: '#aabbcc',
      opacity: 100
    });
    expect(sanitizeBackgroundSetting({ color: 'not-a-color', opacity: -5 })).toEqual({
      color: null,
      opacity: 0
    });
    expect(sanitizeBackgroundSetting({ color: '#fff' })).toEqual({
      color: '#ffffff',
      opacity: 100
    });
  });

  it('sanitizes custom overrides and returns null when invalid', () => {
    expect(sanitizeCustomBackground(null)).toBeNull();
    expect(sanitizeCustomBackground({})).toBeNull();
    expect(sanitizeCustomBackground({ color: 'nope', opacity: 50 })).toBeNull();
    expect(sanitizeCustomBackground({ color: '#ABC', opacity: 50 })).toEqual({
      color: '#aabbcc',
      opacity: 50
    });
    expect(sanitizeCustomBackground({ color: '#fff', opacity: 0 })).toEqual({
      color: '#ffffff',
      opacity: 0
    });
    expect(sanitizeCustomBackground({ color: '#fff', opacity: 200 })).toEqual({
      color: '#ffffff',
      opacity: 100
    });
    expect(sanitizeCustomBackground({ color: '#fff' })).toEqual({
      color: '#ffffff',
      opacity: 100
    });
  });

  it('converts hex + opacity to CSS rgba', () => {
    expect(rgbaFromHex('#0b0f1a', 100)).toBe('rgba(11, 15, 26, 1)');
    expect(rgbaFromHex('#123456', 50)).toBe('rgba(18, 52, 86, 0.5)');
    expect(rgbaFromHex('#ffffff', 0)).toBe('rgba(255, 255, 255, 0)');
    expect(rgbaFromHex('#ABC', 150)).toBe('rgba(170, 187, 204, 1)');
  });

  it('resolves a setting against the fallback colour', () => {
    expect(resolveBackground({ color: null, opacity: 75 }, '#123456')).toEqual({
      color: '#123456',
      opacity: 75,
      css: 'rgba(18, 52, 86, 0.75)'
    });
    expect(resolveBackground({ color: '#ABC', opacity: 25 }, '#123456')).toEqual({
      color: '#aabbcc',
      opacity: 25,
      css: 'rgba(170, 187, 204, 0.25)'
    });
    expect(resolveBackground('bad', '#123456')).toEqual({
      color: '#123456',
      opacity: 100,
      css: 'rgba(18, 52, 86, 1)'
    });
  });

  it('resolves window backgrounds using the active theme base', () => {
    expect(resolveWindowBackground('dark', DEFAULT_BACKGROUND)).toEqual({
      color: '#0b0f1a',
      opacity: 100,
      css: 'rgba(11, 15, 26, 1)'
    });
    expect(resolveWindowBackground('light', DEFAULT_BACKGROUND)).toEqual({
      color: '#eaeff5',
      opacity: 100,
      css: 'rgba(234, 239, 245, 1)'
    });
    expect(resolveWindowBackground('light', { color: null, opacity: 40 })).toEqual({
      color: '#eaeff5',
      opacity: 40,
      css: 'rgba(234, 239, 245, 0.4)'
    });
    expect(resolveWindowBackground('dark', { color: '#ABC', opacity: 30 }).color).toBe(
      '#aabbcc'
    );
  });

  it('resolves terminal backgrounds with instance > connection > global > theme precedence', () => {
    const darkDefault = resolveTerminalBackground('dark', DEFAULT_BACKGROUND);
    expect(darkDefault).toEqual({
      color: '#121826',
      opacity: 100,
      css: 'rgba(18, 24, 38, 1)'
    });
    expect(resolveTerminalBackground('light', DEFAULT_BACKGROUND)).toEqual({
      color: '#ffffff',
      opacity: 100,
      css: 'rgba(255, 255, 255, 1)'
    });

    const global = { color: '#111111', opacity: 30 };
    const connection = { color: '#222222', opacity: 60 };
    const instance = { color: '#333333', opacity: 90 };

    expect(resolveTerminalBackground('dark', global, connection, instance)).toEqual({
      color: '#333333',
      opacity: 90,
      css: 'rgba(51, 51, 51, 0.9)'
    });
    expect(resolveTerminalBackground('dark', global, connection, null)).toEqual({
      color: '#222222',
      opacity: 60,
      css: 'rgba(34, 34, 34, 0.6)'
    });
    expect(resolveTerminalBackground('dark', global, { color: 'bad' }, null)).toEqual({
      color: '#111111',
      opacity: 30,
      css: 'rgba(17, 17, 17, 0.3)'
    });
    expect(resolveTerminalBackground('dark', { color: null, opacity: 45 }, null, null)).toEqual({
      color: '#121826',
      opacity: 45,
      css: 'rgba(18, 24, 38, 0.45)'
    });
    expect(
      resolveTerminalBackground('light', DEFAULT_BACKGROUND, null, {
        color: '#ABCDEF',
        opacity: 0
      })
    ).toEqual({
      color: '#abcdef',
      opacity: 0,
      css: 'rgba(171, 205, 239, 0)'
    });
    expect(resolveTerminalBackground('dark', 'bad', 'worse', 'worst')).toEqual(darkDefault);
  });
});
