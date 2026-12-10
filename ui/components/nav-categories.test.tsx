// @vitest-environment jsdom

import { act } from "react";
import { describe, expect, it, vi } from "vitest";
import { api } from "@/src/api";
import { mockGets } from "@/src/test/api";
import { categories, categoryItems, feed, renderNav } from "@/src/test/nav-categories";

vi.mock("@/src/api", () => ({
  api: {
    GET: vi.fn(),
    POST: vi.fn(),
    PATCH: vi.fn(),
    DELETE: vi.fn(),
  },
}));

const designFeed = {
  id: 11,
  url: "https://example.com/design.xml",
  title: null,
  site_url: null,
  category_id: 3,
  position: 1,
};

describe("NavCategories", () => {
  it("lists the categories returned by the API", async () => {
    mockGets({ categories });

    const { container } = await renderNav();

    expect(api.GET).toHaveBeenCalledWith("/api/categories");
    expect(container.textContent).toContain("Categories");
    expect(container.textContent).toContain("All entries");
    expect(container.textContent).toContain("Favorites");
    expect(container.textContent).toContain("News");
    expect(container.textContent).toContain("Tech");
    expect(container.textContent).toContain("Design");
    expect(container.textContent).toContain("Add category");
  });

  it("shows feeds under their categories as sub items", async () => {
    mockGets({
      categories,
      feeds: [
        {
          ...feed,
          site_url: "https://example.com",
          favicon: "aWNvbg==",
          favicon_mime_type: "image/png",
        },
        designFeed,
      ],
    });

    const { container } = await renderNav();

    expect(api.GET).toHaveBeenCalledWith("/api/feeds");

    const items = [...container.querySelectorAll('[data-slot="sidebar-menu-sub-item"]')];
    expect(items.map((item) => item.textContent)).toEqual([
      "Rust Blog",
      "https://example.com/design.xml",
    ]);

    const [news, , design] = categoryItems(container);
    expect(news.textContent).toContain("Rust Blog");
    expect(design.textContent).toContain("https://example.com/design.xml");
    expect(
      news.querySelector('[data-slot="sidebar-menu-sub-item"] [data-slot="sidebar-menu-button"]')
        ?.className,
    ).toContain("w-full");

    const favicon = news.querySelector<HTMLImageElement>('[data-slot="sidebar-menu-sub-item"] img');
    expect(favicon?.src).toBe("data:image/png;base64,aWNvbg==");
    expect(design.querySelector('[data-slot="sidebar-menu-sub-item"] img')).toBeNull();
  });

  it("shows a warning indicator with the error message for a failed feed", async () => {
    mockGets({
      categories,
      feeds: [{ ...feed, refresh_error_message: "could not fetch feed: timeout" }, designFeed],
    });

    const { container } = await renderNav();

    const warning = container.querySelector<HTMLElement>(
      '[aria-label="Refresh failed: could not fetch feed: timeout"]',
    );
    expect(warning).not.toBeNull();
    expect(
      container.querySelector('[aria-label="Refresh failed: could not fetch feed: timeout"] svg'),
    ).not.toBeNull();

    await act(async () => {
      warning?.focus();
    });

    expect(document.body.textContent).toContain("could not fetch feed: timeout");
  });

  it("shows no warning indicator for a feed without a refresh error", async () => {
    mockGets({ categories, feeds: [feed] });

    const { container } = await renderNav();

    expect(container.querySelector('[aria-label^="Refresh failed"]')).toBeNull();
  });

  it("selects a category or a feed when clicked", async () => {
    mockGets({
      categories,
      feeds: [feed, designFeed],
    });
    const onSelect = vi.fn();

    const { container } = await renderNav({ kind: "all" }, onSelect);

    const [news, , design] = categoryItems(container);
    const newsButton = news.querySelector<HTMLElement>('[data-slot="sidebar-menu-button"]');
    const designFeedButton = design.querySelector<HTMLElement>(
      '[data-slot="sidebar-menu-sub-item"] [data-slot="sidebar-menu-button"]',
    );

    await act(async () => {
      newsButton?.click();
    });
    expect(onSelect).toHaveBeenCalledWith({ kind: "category", id: 1, name: "News" });

    await act(async () => {
      designFeedButton?.click();
    });
    expect(onSelect).toHaveBeenCalledWith({
      kind: "feed",
      id: 11,
      title: "https://example.com/design.xml",
      categoryId: 3,
      categoryName: "Design",
    });
  });

  it("selects all entries when clicked and marks it active", async () => {
    mockGets({ categories });
    const onSelect = vi.fn();

    const { container } = await renderNav({ kind: "category", id: 1, name: "News" }, onSelect);

    const allEntries = [
      ...container.querySelectorAll<HTMLElement>('[data-slot="sidebar-menu-button"]'),
    ].find((button) => button.textContent?.includes("All entries"));
    expect(allEntries).not.toBeUndefined();
    expect(allEntries?.hasAttribute("data-active")).toBe(false);

    await act(async () => {
      allEntries?.click();
    });
    expect(onSelect).toHaveBeenCalledWith({ kind: "all" });

    const active = await renderNav({ kind: "all" });
    const activeAllEntries = [
      ...active.container.querySelectorAll<HTMLElement>('[data-slot="sidebar-menu-button"]'),
    ].find((button) => button.textContent?.includes("All entries"));
    expect(activeAllEntries?.hasAttribute("data-active")).toBe(true);
  });

  it("selects favorites when clicked and marks it active", async () => {
    mockGets({ categories });
    const onSelect = vi.fn();

    const { container } = await renderNav({ kind: "all" }, onSelect);

    const favorites = [
      ...container.querySelectorAll<HTMLElement>('[data-slot="sidebar-menu-button"]'),
    ].find((button) => button.textContent?.includes("Favorites"));
    expect(favorites).not.toBeUndefined();
    expect(favorites?.hasAttribute("data-active")).toBe(false);

    await act(async () => {
      favorites?.click();
    });
    expect(onSelect).toHaveBeenCalledWith({ kind: "favorites" });

    const active = await renderNav({ kind: "favorites" });
    const activeFavorites = [
      ...active.container.querySelectorAll<HTMLElement>('[data-slot="sidebar-menu-button"]'),
    ].find((button) => button.textContent?.includes("Favorites"));
    expect(activeFavorites?.hasAttribute("data-active")).toBe(true);
  });
});
