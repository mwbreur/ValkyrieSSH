import { describe, it, expect } from 'vitest';
import {
  DEFAULT_THRESHOLD,
  evaluateMetricStatus,
  resolveThreshold
} from './metricThresholds';

describe('metricThresholds', () => {
  it('evaluates default thresholds matching core levels (Ok < 60 <= Warn <= 85 < Crit)', () => {
    expect(evaluateMetricStatus(59, DEFAULT_THRESHOLD)).toBe('ok');
    expect(evaluateMetricStatus(60, DEFAULT_THRESHOLD)).toBe('warn');
    expect(evaluateMetricStatus(85, DEFAULT_THRESHOLD)).toBe('warn');
    expect(evaluateMetricStatus(86, DEFAULT_THRESHOLD)).toBe('crit');
  });

  it('respects custom warn/crit thresholds', () => {
    const rule = resolveThreshold({ vram: { warn: 95, crit: 99, ignore: false } }, 'vram');
    expect(evaluateMetricStatus(94, rule)).toBe('ok');
    expect(evaluateMetricStatus(95, rule)).toBe('warn');
    expect(evaluateMetricStatus(99, rule)).toBe('warn');
    expect(evaluateMetricStatus(100, rule)).toBe('crit');
  });

  it('returns neutral unknown status when ignored', () => {
    const rule = resolveThreshold({ vram: { warn: 60, crit: 85, ignore: true } }, 'vram');
    expect(evaluateMetricStatus(99, rule)).toBe('unknown');
  });
});
