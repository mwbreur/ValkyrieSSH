import { describe, expect, it } from 'vitest';
import { XTERM_TRANSPARENT_BACKGROUND, xtermTheme } from './terminalTheme';

describe('xtermTheme background override', () => {
  it('keeps the default opaque surfaces when no override is supplied', () => {
    expect(xtermTheme('dark').background).toBe('#121826');
    expect(xtermTheme('light').background).toBe('#ffffff');
    expect(xtermTheme('dark', undefined).background).toBe('#121826');
  });

  it('applies an override without mutating the base theme', () => {
    const base = xtermTheme('dark');
    const transparent = xtermTheme('dark', XTERM_TRANSPARENT_BACKGROUND);
    expect(transparent.background).toBe('rgba(0,0,0,0)');
    expect(transparent.foreground).toBe(base.foreground);
    expect(transparent.cursor).toBe(base.cursor);
    expect(transparent.red).toBe(base.red);
    expect(xtermTheme('dark').background).toBe('#121826');
  });

  it('overrides each theme independently', () => {
    expect(xtermTheme('light', 'rgba(1, 2, 3, 0.4)').background).toBe('rgba(1, 2, 3, 0.4)');
    expect(xtermTheme('light', 'rgba(1, 2, 3, 0.4)').foreground).toBe('#212121');
  });
});
