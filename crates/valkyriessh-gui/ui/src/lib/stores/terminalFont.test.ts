import { describe, expect, it } from 'vitest';
import {
  clampFontSize,
  computeScaledFontSize,
  DEFAULT_MONO_CHAIN,
  DEFAULT_TERMINAL_FONT_SIZE,
  normalizeMinCols,
  pinchFontSize,
  resolveTerminalFontFamily,
  sanitizeFontFamily
} from './terminalFont';

describe('terminalFont', () => {
  it('clamps font size between 6 and 24 with default 13', () => {
    expect(clampFontSize(undefined)).toBe(DEFAULT_TERMINAL_FONT_SIZE);
    expect(clampFontSize(4)).toBe(6);
    expect(clampFontSize(40)).toBe(24);
    expect(clampFontSize(15.6)).toBe(16);
  });

  it('prepends custom font family ahead of Nerd Font fallback chain', () => {
    expect(resolveTerminalFontFamily('')).toBe(DEFAULT_MONO_CHAIN);
    expect(resolveTerminalFontFamily('JetBrains Mono')).toBe(
      `"JetBrains Mono", ${DEFAULT_MONO_CHAIN}`
    );
    expect(sanitizeFontFamily('Fira Code;\n}')).toBe('Fira Code');
  });

  it('normalizes minCols to supported options (0, 60, 80)', () => {
    expect(normalizeMinCols(undefined)).toBe(0);
    expect(normalizeMinCols(60)).toBe(60);
    expect(normalizeMinCols(80)).toBe(80);
    expect(normalizeMinCols(120)).toBe(0);
  });

  it('scales font size down when viewport columns fall below minCols', () => {
    expect(computeScaledFontSize(13, 41, 0)).toBe(13);
    expect(computeScaledFontSize(13, 80, 60)).toBe(13);
    expect(computeScaledFontSize(13, 41, 60)).toBe(8);
    expect(computeScaledFontSize(13, 41, 80)).toBe(6);
    expect(computeScaledFontSize(13, 20, 80)).toBe(6);
  });

  it('computes clamped font size from pinch-to-zoom distance ratio', () => {
    expect(pinchFontSize(13, 100, 50)).toBe(7);
    expect(pinchFontSize(13, 100, 30)).toBe(6);
    expect(pinchFontSize(13, 100, 200)).toBe(24);
    expect(pinchFontSize(13, 0, 100)).toBe(13);
  });
});
