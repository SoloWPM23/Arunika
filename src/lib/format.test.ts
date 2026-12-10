// Tes format waktu relatif dan ukuran.
import { describe, expect, it } from "vitest";
import { formatBytes, formatRelativeDay } from "./format";

// Waktu acuan tes.
const now = new Date(2026, 10, 18, 15, 0).getTime();
// Membuat timestamp beberapa hari sebelum waktu acuan.
const daysAgo = (days: number, hour = 9) => new Date(2026, 10, 18 - days, hour, 0).getTime();

describe("formatRelativeDay", () => {
  it("uses calendar days and matches the design wording", () => {
    expect(formatRelativeDay(daysAgo(0), now, "en")).toBe("today");
    expect(formatRelativeDay(daysAgo(1, 23), now, "en")).toBe("yesterday");
    expect(formatRelativeDay(daysAgo(3), now, "en")).toBe("3 days ago");
    expect(formatRelativeDay(daysAgo(8), now, "en")).toBe("last week");
    expect(formatRelativeDay(daysAgo(15), now, "en")).toBe("2 weeks ago");
    expect(formatRelativeDay(daysAgo(40), now, "en")).toBe("last month");
    expect(formatRelativeDay(daysAgo(400), now, "en")).toBe("last year");
  });

  it("treats future timestamps as today", () => {
    expect(formatRelativeDay(now + 60_000, now, "en")).toBe("today");
  });

  it("follows the UI language", () => {
    expect(formatRelativeDay(daysAgo(1), now, "id")).toBe("kemarin");
  });
});

describe("formatBytes", () => {
  it("uses decimal units with one fraction digit", () => {
    expect(formatBytes(0, "en")).toBe("0 B");
    expect(formatBytes(999, "en")).toBe("999 B");
    expect(formatBytes(142_000_000, "en")).toBe("142 MB");
    expect(formatBytes(1_234_000_000, "en")).toBe("1.2 GB");
    expect(formatBytes(1_234_000_000, "id")).toBe("1,2 GB");
  });
});
