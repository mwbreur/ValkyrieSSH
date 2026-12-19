// Shared background preference helpers: the global window/terminal backgrounds,
// per-connection / per-session terminal overrides, and the pure resolution rules
// between them. Kept free of DOM/store imports so the no-FOUC pre-paint script and
// unit tests can share the same semantics.
import type { Theme } from '#lib/stores/theme';

/** A stored global background preference. `color: null` follows the theme default. */
export interface BackgroundSetting {
  color: string | null;
  opacity: number;
}

/** A concrete connection or session override: always has both colour and opacity. */
export interface TerminalBackgroundOverride {
  color: string;
  opacity: number;
}

/** The effective background after defaults/overrides have been applied. */
export interface ResolvedBackground {
  color: string;
  opacity: number;
  css: string;
}

/** Default preference: follow the light/dark theme, fully opaque. */
export const DEFAULT_BACKGROUND: BackgroundSetting = { color: null, opacity: 100 };

/** Theme base colours for the window shell (mirrors `--bg` in app.css). */
export const WINDOW_DEFAULT_COLORS: Record<Theme, string> = {
  dark: '#0b0f1a',
  light: '#eaeff5'
};

/** Theme base colours for the terminal surface (mirrors `--surface` in app.css). */
export const TERMINAL_DEFAULT_COLORS: Record<Theme, string> = {
  dark: '#121826',
  light: '#ffffff'
};

/** Last-resort colour for malformed inputs; never expected to paint in practice. */
export const FALLBACK_BACKGROUND_HEX = '#000000';

export interface Rgb {
  r: number;
  g: number;
  b: number;
}

/**
 * Accept `#rgb` and `#rrggbb` (case-insensitive, surrounding whitespace tolerated)
 * and return lowercase `#rrggbb`. Anything else — including alpha hex forms — is
 * rejected so a stored value can never inject arbitrary CSS.
 */
export function normalizeHex(input: unknown): string | null {
  if (typeof input !== 'string') return null;
  const value = input.trim();
  const short = /^#([0-9a-fA-F]{3})$/.exec(value);
  if (short) {
    const [r, g, b] = short[1].toLowerCase();
    return `#${r}${r}${g}${g}${b}${b}`;
  }
  const long = /^#([0-9a-fA-F]{6})$/.exec(value);
  if (long) return `#${long[1].toLowerCase()}`;
  return null;
}

/** Clamp an opacity percentage to an integer in 0..100; invalid values default 100. */
export function clampOpacity(input: unknown): number {
  if (typeof input !== 'number' || !Number.isFinite(input)) return DEFAULT_BACKGROUND.opacity;
  return Math.max(0, Math.min(100, Math.round(input)));
}

/** Sanitize a stored global background preference, falling back per field. */
export function sanitizeBackgroundSetting(raw: unknown): BackgroundSetting {
  if (typeof raw !== 'object' || raw === null) return { ...DEFAULT_BACKGROUND };
  const record = raw as Record<string, unknown>;
  return {
    color: normalizeHex(record.color),
    opacity: clampOpacity(record.opacity)
  };
}

/**
 * Sanitize a connection/session override. An override is only meaningful with a
 * valid colour; invalid shapes return null so resolution falls through to the next
 * precedence level.
 */
export function sanitizeCustomBackground(raw: unknown): TerminalBackgroundOverride | null {
  if (typeof raw !== 'object' || raw === null) return null;
  const record = raw as Record<string, unknown>;
  const color = normalizeHex(record.color);
  if (color === null) return null;
  return { color, opacity: clampOpacity(record.opacity) };
}

/** Parse a normalised hex colour into 0..255 channels. */
export function hexToRgb(hex: unknown): Rgb | null {
  const normalized = normalizeHex(hex);
  if (normalized === null) return null;
  return {
    r: parseInt(normalized.slice(1, 3), 16),
    g: parseInt(normalized.slice(3, 5), 16),
    b: parseInt(normalized.slice(5, 7), 16)
  };
}

/** Build a CSS `rgba(...)` colour from a hex colour and percentage opacity. */
export function rgbaFromHex(hex: string, opacity: number): string {
  const rgb = hexToRgb(hex) ?? (hexToRgb(FALLBACK_BACKGROUND_HEX) as Rgb);
  const alpha = clampOpacity(opacity) / 100;
  return `rgba(${rgb.r}, ${rgb.g}, ${rgb.b}, ${alpha})`;
}

/** Resolve a preference (or raw stored value) against a fallback colour. */
export function resolveBackground(setting: unknown, defaultColor: string): ResolvedBackground {
  const clean = sanitizeBackgroundSetting(setting);
  const color = clean.color ?? normalizeHex(defaultColor) ?? FALLBACK_BACKGROUND_HEX;
  const opacity = clean.opacity;
  return { color, opacity, css: rgbaFromHex(color, opacity) };
}

/** Resolve the window shell background for the active theme. */
export function resolveWindowBackground(theme: Theme, setting: unknown): ResolvedBackground {
  const base = theme === 'light' ? WINDOW_DEFAULT_COLORS.light : WINDOW_DEFAULT_COLORS.dark;
  return resolveBackground(setting, base);
}

/**
 * Resolve a terminal background with precedence:
 * session override > connection default > global terminal background > theme surface.
 */
export function resolveTerminalBackground(
  theme: Theme,
  globalSetting: unknown,
  connectionOverride?: unknown,
  instanceOverride?: unknown
): ResolvedBackground {
  const base = theme === 'light' ? TERMINAL_DEFAULT_COLORS.light : TERMINAL_DEFAULT_COLORS.dark;
  const instance = sanitizeCustomBackground(instanceOverride);
  if (instance !== null) return resolveBackground(instance, base);
  const connection = sanitizeCustomBackground(connectionOverride);
  if (connection !== null) return resolveBackground(connection, base);
  return resolveBackground(globalSetting, base);
}
