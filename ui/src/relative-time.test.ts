import { describe, expect, it } from "vitest";
import { relativeTime } from "./relative-time";

describe("relativeTime", () => {
  it("formats a publishing time relative to the browser's clock", () => {
    const now = Date.parse("2026-12-14T12:00:00Z");
    const formatter = new Intl.RelativeTimeFormat(undefined, { numeric: "auto" });

    expect(relativeTime("2026-12-14T09:00:00Z", now)).toBe(formatter.format(-3, "hour"));
    expect(relativeTime("2026-12-14T12:02:00Z", now)).toBe(formatter.format(2, "minute"));
    expect(relativeTime("not a date", now)).toBe("");
  });
});
