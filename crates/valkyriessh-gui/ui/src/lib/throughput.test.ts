import { describe, expect, it } from "vitest";
import { rollingRate, formatRate, RATE_WINDOW_MS } from "#lib/throughput";

describe("rollingRate", () => {
  it("degrades to no signal on malformed or thin input", () => {
    expect(rollingRate(null)).toBeUndefined();
    expect(rollingRate(undefined)).toBeUndefined();
    expect(rollingRate([])).toBeUndefined();
    expect(rollingRate([{ tsMs: 0, bytesDone: 5 }])).toBeUndefined();
  });

  it("averages bytes over the window between two in-window samples", () => {
    expect(
      rollingRate([
        { tsMs: 0, bytesDone: 0 },
        { tsMs: 2000, bytesDone: 1000 },
      ]),
    ).toBe(500);
  });

  it("uses the oldest sample inside the window, not one further back", () => {
    expect(rollingRate([
      { tsMs: 0, bytesDone: 0 },
      { tsMs: 6000, bytesDone: 3000 },
      { tsMs: 7000, bytesDone: 4000 },
    ])).toBe(1000);
    expect(rollingRate([{ tsMs: 0, bytesDone: 0 }, { tsMs: 6000, bytesDone: 3000 }])).toBeUndefined();
  });

  it("refuses a byte count that went backwards and same-timestamp pairs", () => {
    expect(rollingRate([{ tsMs: 0, bytesDone: 500 }, { tsMs: 1000, bytesDone: 200 }])).toBeUndefined();
    expect(rollingRate([{ tsMs: 5, bytesDone: 0 }, { tsMs: 5, bytesDone: 10 }])).toBeUndefined();
  });

  it("filters malformed entries before averaging", () => {
    expect(rollingRate([
      { tsMs: 0, bytesDone: 0 },
      null as never,
      { tsMs: Number.NaN, bytesDone: 9 },
      { tsMs: 1000, bytesDone: 500 },
    ])).toBe(500);
    expect(RATE_WINDOW_MS).toBe(5000);
  });
});

describe("formatRate", () => {
  it("has no string for a missing, zero or negative rate", () => {
    expect(formatRate(null)).toBeNull();
    expect(formatRate(undefined)).toBeNull();
    expect(formatRate(0)).toBeNull();
    expect(formatRate(-3)).toBeNull();
    expect(formatRate(Number.NaN)).toBeNull();
  });

  it("scales through the binary units with one decimal", () => {
    expect(formatRate(512)).toBe("512 B/s");
    expect(formatRate(950 * 1024)).toBe("950 KiB/s");
    expect(formatRate(1.5 * 1024 * 1024)).toBe("1.5 MiB/s");
    expect(formatRate(3 * 1024 ** 3)).toBe("3 GiB/s");
  });
});
