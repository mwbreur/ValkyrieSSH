// @vitest-environment jsdom
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { beforeEach, describe, expect, it } from 'vitest';

// Execute the real app.html pre-paint script so the no-FOUC window background path
// stays in lockstep with the foreground store defaults.
const html = readFileSync(resolve(process.cwd(), 'src', 'app.html'), 'utf8');
const script = /<script>([\s\S]*?)<\/script>/.exec(html)?.[1] ?? '';

describe('app.html pre-paint window background', () => {
  beforeEach(() => {
    localStorage.clear();
    document.documentElement.removeAttribute('data-theme');
    document.documentElement.removeAttribute('data-os');
    document.documentElement.style.removeProperty('--window-bg');
  });

  it('paints the dark window base before first frame when nothing is stored', () => {
    new Function(script)();
    expect(document.documentElement.getAttribute('data-theme')).toBe('dark');
    expect(document.documentElement.style.getPropertyValue('--window-bg')).toBe(
      'rgba(11, 15, 26, 1)'
    );
  });

  it('uses the light window base for the light theme', () => {
    localStorage.setItem('valkyriessh-theme', 'light');
    new Function(script)();
    expect(document.documentElement.getAttribute('data-theme')).toBe('light');
    expect(document.documentElement.style.getPropertyValue('--window-bg')).toBe(
      'rgba(234, 239, 245, 1)'
    );
  });

  it('validates and applies the localStorage mirror with normalized hex and clamped opacity', () => {
    localStorage.setItem('valkyriessh-theme', 'light');
    localStorage.setItem(
      'valkyriessh-window-bg',
      JSON.stringify({ color: '#ABC', opacity: 50 })
    );
    new Function(script)();
    expect(document.documentElement.style.getPropertyValue('--window-bg')).toBe(
      'rgba(170, 187, 204, 0.5)'
    );

    localStorage.setItem(
      'valkyriessh-window-bg',
      JSON.stringify({ color: null, opacity: 150 })
    );
    new Function(script)();
    expect(document.documentElement.style.getPropertyValue('--window-bg')).toBe(
      'rgba(234, 239, 245, 1)'
    );
  });

  it('falls back safely on malformed stored JSON or invalid fields', () => {
    localStorage.setItem('valkyriessh-theme', 'dark');
    localStorage.setItem(
      'valkyriessh-window-bg',
      JSON.stringify({ color: 'red;background:url(x)', opacity: 'loud' })
    );
    new Function(script)();
    expect(document.documentElement.style.getPropertyValue('--window-bg')).toBe(
      'rgba(11, 15, 26, 1)'
    );

    localStorage.setItem('valkyriessh-window-bg', '{not json');
    new Function(script)();
    expect(document.documentElement.style.getPropertyValue('--window-bg')).toBe(
      'rgba(11, 15, 26, 1)'
    );
  });
});
