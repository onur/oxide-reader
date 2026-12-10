// @vitest-environment jsdom

import { act } from "react";
import { describe, expect, it, vi } from "vitest";
import { api } from "@/src/api";
import { mockGets } from "@/src/test/api";
import { dragEvent } from "@/src/test/dom";
import {
  categories,
  categoryItems,
  feedA,
  feedB,
  feedC,
  renderNav,
  techFeed,
} from "@/src/test/nav-categories";

vi.mock("@/src/api", () => ({
  api: {
    GET: vi.fn(),
    POST: vi.fn(),
    PATCH: vi.fn(),
    DELETE: vi.fn(),
  },
}));

describe("NavCategories drag and drop", () => {
  it("reorders feeds within their category when one is dropped onto another", async () => {
    mockGets({
      categories: [categories[0]],
      feeds: [feedA, feedB, feedC],
    });
    vi.mocked(api.PATCH).mockResolvedValue({ data: {} } as never);

    const { container } = await renderNav();

    await act(async () => {});

    function feedItems() {
      return [...container.querySelectorAll<HTMLLIElement>('[data-slot="sidebar-menu-sub-item"]')];
    }

    const [firstFeed, , thirdFeed] = feedItems();

    await act(async () => {
      firstFeed.dispatchEvent(dragEvent("dragstart"));
    });

    await act(async () => {
      thirdFeed.dispatchEvent(dragEvent("dragover", -1));
    });

    await act(async () => {
      thirdFeed.dispatchEvent(dragEvent("drop"));
    });

    expect(api.PATCH).toHaveBeenCalledTimes(1);
    expect(api.PATCH).toHaveBeenCalledWith("/api/feeds/{id}", {
      params: { path: { id: 10 } },
      body: { index: 1 },
    });
    expect(feedItems().map((feed) => feed.textContent)).toEqual(["Feed B", "Feed A", "Feed C"]);
  });

  it("moves a feed into another category when dropped onto one of its feeds", async () => {
    mockGets({
      categories: [categories[0], categories[1]],
      feeds: [feedA, techFeed],
    });
    vi.mocked(api.PATCH).mockResolvedValue({ data: {} } as never);

    const { container } = await renderNav();

    await act(async () => {});

    const [firstFeed, secondFeed] = [
      ...container.querySelectorAll<HTMLLIElement>('[data-slot="sidebar-menu-sub-item"]'),
    ];

    await act(async () => {
      firstFeed.dispatchEvent(dragEvent("dragstart"));
    });

    await act(async () => {
      secondFeed.dispatchEvent(dragEvent("dragover", -1));
    });

    await act(async () => {
      secondFeed.dispatchEvent(dragEvent("drop"));
    });

    expect(api.PATCH).toHaveBeenCalledWith("/api/feeds/{id}", {
      params: { path: { id: 10 } },
      body: { category_id: 2, index: 0 },
    });

    const [news, tech] = categoryItems(container);
    expect(news.textContent).not.toContain("Feed A");
    expect(tech.textContent).toContain("Feed A");
    expect(tech.textContent).toContain("Feed B");
  });

  it("moves a feed to another category when dropped on that category", async () => {
    mockGets({
      categories: [categories[0], categories[1]],
      feeds: [feedA, techFeed],
    });
    vi.mocked(api.PATCH).mockResolvedValue({ data: {} } as never);

    const { container } = await renderNav();

    await act(async () => {});

    const feedItem = container.querySelector<HTMLLIElement>('[data-slot="sidebar-menu-sub-item"]');
    const tech = categoryItems(container)[1];
    const techButton = tech.querySelector<HTMLElement>('[data-slot="sidebar-menu-button"]');
    expect(techButton).not.toBeNull();

    await act(async () => {
      feedItem?.dispatchEvent(dragEvent("dragstart"));
    });

    await act(async () => {
      techButton?.dispatchEvent(dragEvent("dragover"));
    });

    await act(async () => {
      techButton?.dispatchEvent(dragEvent("drop"));
    });

    expect(api.PATCH).toHaveBeenCalledWith("/api/feeds/{id}", {
      params: { path: { id: 10 } },
      body: { category_id: 2, index: 1 },
    });

    const [, moved] = categoryItems(container);
    expect(moved.textContent).toContain("Feed B");
    expect(moved.textContent).toContain("Feed A");
  });

  it("does not drop a feed into a gap in another category's feed list", async () => {
    mockGets({
      categories: [categories[0], categories[1]],
      feeds: [feedA, techFeed],
    });
    vi.mocked(api.PATCH).mockResolvedValue({ data: {} } as never);

    const { container } = await renderNav();

    await act(async () => {});

    const feedItem = container.querySelector<HTMLLIElement>('[data-slot="sidebar-menu-sub-item"]');
    const tech = categoryItems(container)[1];
    const subList = tech.querySelector<HTMLElement>('[data-slot="sidebar-menu-sub"]');
    expect(subList).not.toBeNull();

    await act(async () => {
      feedItem?.dispatchEvent(dragEvent("dragstart"));
    });

    await act(async () => {
      subList?.dispatchEvent(dragEvent("dragover"));
    });

    await act(async () => {
      subList?.dispatchEvent(dragEvent("drop"));
    });

    expect(api.PATCH).not.toHaveBeenCalled();

    const [news] = categoryItems(container);
    expect(news.textContent).toContain("Feed A");
  });

  it("reorders categories when one is dropped onto another", async () => {
    mockGets({ categories });
    vi.mocked(api.PATCH).mockResolvedValue({ data: categories[0] } as never);

    const { container } = await renderNav();

    await act(async () => {});

    const [news, , design] = categoryItems(container);

    await act(async () => {
      news.dispatchEvent(dragEvent("dragstart"));
    });

    await act(async () => {
      design.dispatchEvent(dragEvent("dragover"));
    });

    await act(async () => {
      design.dispatchEvent(dragEvent("drop"));
    });

    expect(api.PATCH).toHaveBeenCalledWith("/api/categories/{id}", {
      params: { path: { id: 1 } },
      body: { index: 2 },
    });

    const names = [...container.querySelectorAll('[data-slot="sidebar-menu-button"] span')].map(
      (span) => span.textContent,
    );
    expect(names.slice(2, 5)).toEqual(["Tech", "Design", "News"]);
  });
});
