import { describe, expect, it } from "vitest";
import html from "../index.html?raw";

describe("index.html", () => {
  it("uses Oxide Reader as the page title", () => {
    expect(html).toContain("<title>Oxide Reader</title>");
  });

  it("links the feed icon as the favicon", () => {
    expect(html).toContain('<link rel="icon" type="image/svg+xml" href="/favicon.svg" />');
  });

  it("links the web app manifest", () => {
    expect(html).toContain('<link rel="manifest" href="/manifest.webmanifest" />');
  });

  it("includes iOS home-screen meta tags and apple-touch-icon", () => {
    expect(html).toContain(
      '<link rel="apple-touch-icon" sizes="180x180" href="/apple-touch-icon.png" />',
    );
    expect(html).toContain('<meta name="theme-color" content="#ffffff" />');
    expect(html).toContain('<meta name="mobile-web-app-capable" content="yes" />');
    expect(html).toContain('<meta name="apple-mobile-web-app-capable" content="yes" />');
    expect(html).toContain('setAttribute("content", dark ? "#0a0a0a" : "#ffffff")');
    expect(html).toContain('<meta name="apple-mobile-web-app-title" content="Oxide" />');
    expect(html).toContain(
      '<meta name="apple-mobile-web-app-status-bar-style" content="default" />',
    );
  });
});
