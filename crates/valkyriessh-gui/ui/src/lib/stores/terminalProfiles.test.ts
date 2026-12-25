import { beforeEach, describe, expect, it } from 'vitest';
import { DEFAULT_TERMINAL_FONT_SIZE, terminalFont } from './terminalFont';
import {
  addProfile,
  findProfile,
  parseProfiles,
  removeProfile,
  sanitizeProfileName,
  terminalProfiles,
  updateProfile
} from './terminalProfiles';

describe('terminalProfiles', () => {
  beforeEach(() => {
    terminalFont.reset();
  });

  it('sanitizes names: trims, drops line breaks, caps length', () => {
    expect(sanitizeProfileName('  Alpha  ')).toBe('Alpha');
    expect(sanitizeProfileName('Al\npha')).toBe('Alpha');
    expect(sanitizeProfileName('x'.repeat(80))).toHaveLength(40);
    expect(sanitizeProfileName(null)).toBe('');
    expect(sanitizeProfileName('   ')).toBe('');
  });

  it('parses migration-safely: garbage in → sanitized list, duplicates keep first', () => {
    expect(parseProfiles(null)).toEqual([]);
    expect(parseProfiles('not-an-array')).toEqual([]);
    expect(
      parseProfiles([
        { name: 'Alpha', fontFamily: 'Fira Code', fontSize: 18 },
        { name: 'Alpha', fontFamily: 'Consolas', fontSize: 20 },
        { fontFamily: 'orphan' },
        { name: '   ', fontFamily: 'orphan' },
        { name: 'Beta', fontSize: 99, fontFamily: 'JetBrains Mono;\n}' }
      ])
    ).toEqual([
      { name: 'Alpha', fontFamily: 'Fira Code', fontSize: 18 },
      { name: 'Beta', fontFamily: 'JetBrains Mono', fontSize: 24 }
    ]);
  });

  it('falls back to terminalFont defaults for missing or invalid fields', () => {
    expect(parseProfiles([{ name: 'Bare' }])).toEqual([
      { name: 'Bare', fontFamily: '', fontSize: DEFAULT_TERMINAL_FONT_SIZE }
    ]);
    expect(parseProfiles([{ name: 'Bad', fontSize: 'big', fontFamily: 42 }])).toEqual([
      { name: 'Bad', fontFamily: '', fontSize: DEFAULT_TERMINAL_FONT_SIZE }
    ]);
  });

  it('addProfile appends new names and upserts known ones in place', () => {
    const base = [{ name: 'Alpha', fontFamily: '', fontSize: 13 }];
    const added = addProfile(base, 'Beta', { fontFamily: 'Fira Code', fontSize: 99 });
    expect(added).toHaveLength(2);
    expect(added[1]).toEqual({ name: 'Beta', fontFamily: 'Fira Code', fontSize: 24 });

    const upserted = addProfile(added, 'Alpha', { fontFamily: 'Consolas', fontSize: 16 });
    expect(upserted).toHaveLength(2);
    expect(upserted[0]).toEqual({ name: 'Alpha', fontFamily: 'Consolas', fontSize: 16 });

    expect(addProfile(base, '', { fontFamily: '', fontSize: 13 })).toBe(base);
  });

  it('updateProfile patches known profiles through the clamps and no-ops otherwise', () => {
    const base = [{ name: 'Alpha', fontFamily: '', fontSize: 13 }];
    expect(updateProfile(base, 'Alpha', { fontSize: 5 })).toEqual([
      { name: 'Alpha', fontFamily: '', fontSize: 6 }
    ]);
    expect(updateProfile(base, 'Missing', { fontSize: 20 })).toEqual(base);
    expect(updateProfile(base, '', { fontSize: 20 })).toBe(base);
  });

  it('removeProfile drops the exact name; findProfile resolves trimmed names', () => {
    const base = [{ name: 'Alpha', fontFamily: '', fontSize: 13 }];
    expect(removeProfile(base, ' Alpha ')).toEqual([]);
    expect(removeProfile(base, 'Beta')).toEqual(base);
    expect(findProfile(base, 'Alpha')).toEqual(base[0]);
    expect(findProfile(base, 'nope')).toBeNull();
  });

  it('store save captures the current terminalFont settings', () => {
    const next = terminalProfiles.save('Saved-Alpha');
    expect(next.some((p) => p.name === 'Saved-Alpha')).toBe(true);
    const profile = findProfile(terminalProfiles.get(), 'Saved-Alpha');
    expect(profile).toEqual({
      name: 'Saved-Alpha',
      fontFamily: terminalFont.get().fontFamily,
      fontSize: terminalFont.get().fontSize
    });
  });

  it('store apply writes the profile into terminalFont and misses cleanly', () => {
    terminalProfiles.save('Saved-Beta');
    terminalProfiles.update('Saved-Beta', { fontFamily: 'JetBrains Mono', fontSize: 20 });
    expect(terminalProfiles.apply('Saved-Beta')).toBe(true);
    expect(terminalFont.get()).toEqual({ fontFamily: 'JetBrains Mono', fontSize: 20, minCols: 0 });

    expect(terminalProfiles.apply('No-Such-Name')).toBe(false);
    expect(terminalFont.get().fontSize).toBe(20);
  });

  it('store remove deletes a saved profile', () => {
    terminalProfiles.save('Saved-Gamma');
    terminalProfiles.remove('Saved-Gamma');
    expect(findProfile(terminalProfiles.get(), 'Saved-Gamma')).toBeNull();
  });
});
