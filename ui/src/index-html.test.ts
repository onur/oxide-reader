import { describe, expect, it } from "vitest";
import html from "../index.html?raw";

describe("index.html", () => {
  it("uses Oxide Reader as the page title", () => {
    expect(html).toContain("<title>Oxide Reader</title>");
  });

  it("links the feed icon as the favicon", () => {
    expect(html).toContain('<link rel="icon" type="image/svg+xml" href="/favicon.svg" />');
  });
});
