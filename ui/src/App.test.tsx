// @vitest-environment jsdom

import { act } from "react";
import { describe, expect, it, vi } from "vitest";
import App from "./App.tsx";
import { api } from "./api";
import {
  announceFeedAdded,
  announceFeedDeleted,
  announceFeedRefreshed,
  announceFeedUpdated,
} from "./feed-events";
import { mockGets } from "./test/api";
import { render } from "./test/render";

vi.mock("@/src/api", () => ({
  api: {
    GET: vi.fn().mockResolvedValue({ data: [] }),
    POST: vi.fn(),
    PATCH: vi.fn(),
    DELETE: vi.fn(),
  },
}));

const categories = [{ id: 1, name: "News", position: 2 }];
const feeds = [
  {
    id: 10,
    url: "https://example.com/rust.xml",
    title: "Rust Blog",
    category_id: 1,
    position: 1,
  },
];

describe("App", () => {
  it("renders the sidebar layout with every entry by default", async () => {
    mockGets({ categories, feeds });

    const { container } = await render(<App />);

    expect(container.querySelector("main")).not.toBeNull();
    expect(container.querySelector("header")?.className).toBe(
      "flex h-16 shrink-0 items-center gap-2 transition-[width,height] ease-linear group-has-data-[collapsible=icon]/sidebar-wrapper:h-12",
    );
    expect(container.querySelector('[data-slot="sidebar"]')).not.toBeNull();
    expect(container.querySelector('[data-slot="breadcrumb-page"]')?.textContent).toBe(
      "All entries",
    );
    expect(container.textContent).toContain("Categories");
    expect(container.textContent).toContain("Add a feed");
    expect(container.textContent).not.toContain("Platform");
    const sidebarLabels = [
      ...container.querySelectorAll('[data-slot="sidebar-menu-button"] span'),
    ].map((span) => span.textContent);
    expect(sidebarLabels.indexOf("Add category")).toBeLessThan(sidebarLabels.indexOf("Add a feed"));
    expect(container.textContent).not.toContain("Playground");
    expect(container.textContent).not.toContain("Models");
    expect(container.textContent).not.toContain("Documentation");
    expect(container.textContent).not.toContain("Projects");
    expect(container.textContent).toContain("No entries yet.");
    expect(container.querySelector('[data-sidebar="trigger"]')).not.toBeNull();
    expect(container.querySelector("main > div > div")?.className).toContain("overflow-hidden");

    const sidebarHeader = container.querySelector('[data-slot="sidebar-header"]');
    expect(sidebarHeader?.textContent).toContain("Oxide Reader");
    expect(sidebarHeader?.textContent).toContain("dev");
    expect(sidebarHeader?.querySelector("button")).toBeNull();

    const sidebarFooter = container.querySelector('[data-slot="sidebar-footer"]');
    expect(sidebarFooter?.textContent).toContain("Theme");

    expect(api.GET).toHaveBeenCalledWith("/api/entries", {
      params: {
        query: {
          feed_id: undefined,
          category_id: undefined,
          favorite: undefined,
          read: undefined,
          cursor: undefined,
        },
      },
    });
  });

  it("keeps categories and feeds visible when the sidebar is collapsed", async () => {
    mockGets({ categories, feeds });

    const { container } = await render(<App />);

    const trigger = container.querySelector<HTMLButtonElement>('[data-sidebar="trigger"]');
    expect(trigger).not.toBeNull();
    await act(async () => {
      trigger?.click();
    });

    expect(container.querySelector('[data-slot="sidebar"]')?.getAttribute("data-collapsible")).toBe(
      "icon",
    );
    const visibleInIconMode = [
      ...container.querySelectorAll(
        '[data-slot="sidebar-group"], [data-slot="sidebar-menu-sub"], [data-slot="sidebar-menu-sub-button"]',
      ),
    ];
    expect(visibleInIconMode.length).toBeGreaterThan(0);
    for (const element of visibleInIconMode) {
      expect(element.className).not.toContain("group-data-[collapsible=icon]:hidden");
    }
    expect(container.textContent).toContain("News");
    expect(container.textContent).toContain("Rust Blog");
  });

  it("reloads entries when a feed is added", async () => {
    mockGets({ categories, feeds });
    await render(<App />);
    vi.mocked(api.GET).mockClear();

    await act(async () => {
      announceFeedAdded({ id: 11 } as never);
    });
    await act(async () => {});

    expect(api.GET).toHaveBeenCalledWith("/api/entries", {
      params: {
        query: {
          feed_id: undefined,
          category_id: undefined,
          favorite: undefined,
          read: undefined,
          cursor: undefined,
        },
      },
    });
  });

  it("reloads entries when a feed is updated", async () => {
    mockGets({ categories, feeds });
    await render(<App />);
    vi.mocked(api.GET).mockClear();

    await act(async () => {
      announceFeedUpdated({ id: 10 } as never);
    });
    await act(async () => {});

    expect(api.GET).toHaveBeenCalledWith("/api/entries", {
      params: {
        query: {
          feed_id: undefined,
          category_id: undefined,
          favorite: undefined,
          read: undefined,
          cursor: undefined,
        },
      },
    });
  });

  it("reloads entries when a feed is refreshed", async () => {
    mockGets({ categories, feeds });
    await render(<App />);
    vi.mocked(api.GET).mockClear();

    await act(async () => {
      announceFeedRefreshed({ id: 10 } as never);
    });
    await act(async () => {});

    expect(api.GET).toHaveBeenCalledWith("/api/entries", {
      params: {
        query: {
          feed_id: undefined,
          category_id: undefined,
          favorite: undefined,
          read: undefined,
          cursor: undefined,
        },
      },
    });
  });

  it("reloads entries when a feed is deleted", async () => {
    mockGets({ categories, feeds });
    await render(<App />);
    vi.mocked(api.GET).mockClear();

    await act(async () => {
      announceFeedDeleted({ id: 10 } as never);
    });
    await act(async () => {});

    expect(api.GET).toHaveBeenCalledWith("/api/entries", {
      params: {
        query: {
          feed_id: undefined,
          category_id: undefined,
          favorite: undefined,
          read: undefined,
          cursor: undefined,
        },
      },
    });
  });

  it("shows only a feed's entries with a category and feed breadcrumb", async () => {
    mockGets({ categories, feeds });

    const { container } = await render(<App />);

    const feedButton = [
      ...container.querySelectorAll<HTMLElement>(
        '[data-slot="sidebar-menu-sub-item"] [data-slot="sidebar-menu-button"]',
      ),
    ].find((button) => button.textContent?.includes("Rust Blog"));
    expect(feedButton).not.toBeNull();

    await act(async () => {
      feedButton?.click();
    });

    expect(api.GET).toHaveBeenCalledWith("/api/entries", {
      params: {
        query: {
          feed_id: 10,
          category_id: undefined,
          favorite: undefined,
          read: undefined,
          cursor: undefined,
        },
      },
    });

    const links = [...container.querySelectorAll('[data-slot="breadcrumb-link"]')];
    const pages = [...container.querySelectorAll('[data-slot="breadcrumb-page"]')];
    expect(links.map((link) => link.textContent)).toEqual(["News"]);
    expect(pages.map((page) => page.textContent)).toEqual(["Rust Blog"]);
  });

  it("returns to all entries from the sidebar", async () => {
    mockGets({ categories, feeds });

    const { container } = await render(<App />);

    const categoryButton = [
      ...container.querySelectorAll<HTMLElement>('[data-slot="sidebar-menu-button"]'),
    ].find((button) => button.textContent?.includes("News"));
    expect(categoryButton).not.toBeUndefined();

    await act(async () => {
      categoryButton?.click();
    });

    const allEntriesButton = [
      ...container.querySelectorAll<HTMLElement>('[data-slot="sidebar-menu-button"]'),
    ].find((button) => button.textContent?.includes("All entries"));
    expect(allEntriesButton).not.toBeUndefined();

    await act(async () => {
      allEntriesButton?.click();
    });

    expect(api.GET).toHaveBeenCalledWith("/api/entries", {
      params: {
        query: {
          feed_id: undefined,
          category_id: undefined,
          favorite: undefined,
          read: undefined,
          cursor: undefined,
        },
      },
    });
    expect(container.querySelector('[data-slot="breadcrumb-page"]')?.textContent).toBe(
      "All entries",
    );
  });

  it("closes the mobile sidebar when a feed is selected", async () => {
    mockGets({ categories, feeds });
    const originalWidth = window.innerWidth;
    Object.defineProperty(window, "innerWidth", { configurable: true, writable: true, value: 375 });

    try {
      await render(<App />);

      const toggle = document.querySelector<HTMLButtonElement>('[data-slot="sidebar-trigger"]');
      expect(toggle).not.toBeNull();
      await act(async () => {
        toggle?.click();
      });
      await act(async () => {
        await new Promise((resolve) => setTimeout(resolve, 0));
      });

      const sheet = document.querySelector('[data-mobile="true"]');
      expect(sheet).not.toBeNull();

      const feedButton = [
        ...document.querySelectorAll<HTMLElement>('[data-slot="sidebar-menu-button"]'),
      ].find((button) => button.textContent?.includes("Rust Blog"));
      expect(feedButton).not.toBeUndefined();
      await act(async () => {
        feedButton?.click();
      });

      await act(async () => {
        await new Promise((resolve) => setTimeout(resolve, 0));
      });

      expect(document.querySelector('[data-mobile="true"]')).toBeNull();
      expect(document.querySelector('[data-slot="breadcrumb-page"]')?.textContent).toBe(
        "Rust Blog",
      );
    } finally {
      Object.defineProperty(window, "innerWidth", {
        configurable: true,
        writable: true,
        value: originalWidth,
      });
    }
  });

  it("filters entries by read state from the header", async () => {
    mockGets({ categories, feeds });

    const { container } = await render(<App />);

    const filter = container.querySelector<HTMLElement>('[aria-label="Read state"]');
    expect(filter?.textContent).toContain("All");

    await act(async () => {
      filter?.click();
    });
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
    expect(document.documentElement.style.overflowY).not.toBe("hidden");
    const unread = [
      ...document.querySelectorAll<HTMLElement>('[data-slot="dropdown-menu-radio-item"]'),
    ].find((item) => item.textContent === "Unread");
    expect(unread).not.toBeUndefined();
    await act(async () => {
      unread?.click();
    });

    expect(api.GET).toHaveBeenLastCalledWith("/api/entries", {
      params: {
        query: {
          feed_id: undefined,
          category_id: undefined,
          favorite: undefined,
          read: false,
          cursor: undefined,
        },
      },
    });

    await act(async () => {
      filter?.click();
    });
    const read = [
      ...document.querySelectorAll<HTMLElement>('[data-slot="dropdown-menu-radio-item"]'),
    ].find((item) => item.textContent === "Read");
    expect(read).not.toBeUndefined();
    await act(async () => {
      read?.click();
    });

    expect(api.GET).toHaveBeenLastCalledWith("/api/entries", {
      params: {
        query: {
          feed_id: undefined,
          category_id: undefined,
          favorite: undefined,
          read: true,
          cursor: undefined,
        },
      },
    });
  });

  it("reloads entries from the refresh button", async () => {
    mockGets({ categories, feeds });

    const { container } = await render(<App />);
    vi.mocked(api.GET).mockClear();

    const refresh = container.querySelector<HTMLButtonElement>('[aria-label="Refresh entries"]');
    expect(refresh).not.toBeNull();
    await act(async () => {
      refresh?.click();
    });
    await act(async () => {});

    expect(api.GET).toHaveBeenCalledWith("/api/entries", {
      params: {
        query: {
          feed_id: undefined,
          category_id: undefined,
          favorite: undefined,
          read: undefined,
          cursor: undefined,
        },
      },
    });
  });

  it("remembers the collapsed sidebar across loads", async () => {
    mockGets({ categories, feeds });

    const first = await render(<App />);
    const trigger = first.container.querySelector<HTMLButtonElement>('[data-sidebar="trigger"]');
    await act(async () => {
      trigger?.click();
    });
    expect(localStorage.getItem("sidebar-open")).toBe("false");
    first.unmount();

    const second = await render(<App />);
    expect(
      second.container.querySelector('[data-slot="sidebar"]')?.getAttribute("data-collapsible"),
    ).toBe("icon");
    second.unmount();
  });

  it("remembers the read filter across loads", async () => {
    mockGets({ categories, feeds });

    const first = await render(<App />);
    const filter = first.container.querySelector<HTMLElement>('[aria-label="Read state"]');
    await act(async () => {
      filter?.click();
    });
    const unread = [
      ...document.querySelectorAll<HTMLElement>('[data-slot="dropdown-menu-radio-item"]'),
    ].find((item) => item.textContent === "Unread");
    await act(async () => {
      unread?.click();
    });
    expect(localStorage.getItem("read-filter")).toBe("unread");
    first.unmount();

    mockGets({ categories, feeds });
    vi.mocked(api.GET).mockClear();
    const second = await render(<App />);
    expect(
      second.container.querySelector<HTMLElement>('[aria-label="Read state"]')?.textContent,
    ).toContain("Unread");
    expect(api.GET).toHaveBeenCalledWith("/api/entries", {
      params: {
        query: {
          feed_id: undefined,
          category_id: undefined,
          favorite: undefined,
          read: false,
          cursor: undefined,
        },
      },
    });
    second.unmount();
  });

  it("remembers the active selection across loads", async () => {
    mockGets({ categories, feeds });

    const first = await render(<App />);
    const feedButton = [
      ...first.container.querySelectorAll<HTMLElement>(
        '[data-slot="sidebar-menu-sub-item"] [data-slot="sidebar-menu-button"]',
      ),
    ].find((button) => button.textContent?.includes("Rust Blog"));
    await act(async () => {
      feedButton?.click();
    });
    expect(JSON.parse(localStorage.getItem("selection") ?? "null")).toEqual({
      kind: "feed",
      id: 10,
      title: "Rust Blog",
      categoryId: 1,
      categoryName: "News",
    });
    first.unmount();

    mockGets({ categories, feeds });
    vi.mocked(api.GET).mockClear();
    const second = await render(<App />);
    expect(second.container.querySelector('[data-slot="breadcrumb-page"]')?.textContent).toBe(
      "Rust Blog",
    );
    expect(
      [...second.container.querySelectorAll('[data-slot="breadcrumb-link"]')].map(
        (link) => link.textContent,
      ),
    ).toEqual(["News"]);
    expect(api.GET).toHaveBeenCalledWith("/api/entries", {
      params: {
        query: {
          feed_id: 10,
          category_id: undefined,
          favorite: undefined,
          read: undefined,
          cursor: undefined,
        },
      },
    });
    second.unmount();
  });

  it("falls back to default state when stored values are invalid", async () => {
    localStorage.setItem("sidebar-open", "maybe");
    localStorage.setItem("read-filter", "bogus");
    localStorage.setItem("selection", "{not json");
    mockGets({ categories, feeds });

    const { container } = await render(<App />);

    expect(container.querySelector('[data-slot="sidebar"]')?.getAttribute("data-state")).toBe(
      "expanded",
    );
    expect(container.querySelector('[data-slot="breadcrumb-page"]')?.textContent).toBe(
      "All entries",
    );
    expect(
      container.querySelector<HTMLElement>('[aria-label="Read state"]')?.textContent,
    ).toContain("All");
    expect(api.GET).toHaveBeenCalledWith("/api/entries", {
      params: {
        query: {
          feed_id: undefined,
          category_id: undefined,
          favorite: undefined,
          read: undefined,
          cursor: undefined,
        },
      },
    });
  });

  it("falls back to all entries when the saved feed or category is gone", async () => {
    localStorage.setItem(
      "selection",
      JSON.stringify({ kind: "feed", id: 99, title: "Gone", categoryId: 1, categoryName: "News" }),
    );
    mockGets({ categories, feeds });

    const first = await render(<App />);
    expect(first.container.querySelector('[data-slot="breadcrumb-page"]')?.textContent).toBe(
      "All entries",
    );
    expect(JSON.parse(localStorage.getItem("selection") ?? "null")).toEqual({ kind: "all" });
    expect(api.GET).toHaveBeenCalledWith("/api/entries", {
      params: {
        query: {
          feed_id: undefined,
          category_id: undefined,
          favorite: undefined,
          read: undefined,
          cursor: undefined,
        },
      },
    });
    first.unmount();

    localStorage.setItem("selection", JSON.stringify({ kind: "category", id: 99, name: "Gone" }));
    mockGets({ categories, feeds });
    vi.mocked(api.GET).mockClear();

    const second = await render(<App />);
    expect(second.container.querySelector('[data-slot="breadcrumb-page"]')?.textContent).toBe(
      "All entries",
    );
    expect(api.GET).toHaveBeenCalledWith("/api/entries", {
      params: {
        query: {
          feed_id: undefined,
          category_id: undefined,
          favorite: undefined,
          read: undefined,
          cursor: undefined,
        },
      },
    });
    second.unmount();
  });

  it("refreshes saved selection names from the loaded library", async () => {
    localStorage.setItem(
      "selection",
      JSON.stringify({
        kind: "feed",
        id: 10,
        title: "Old Rust",
        categoryId: 1,
        categoryName: "Old News",
      }),
    );
    mockGets({
      categories: [
        { id: 1, name: "News", position: 1 },
        { id: 2, name: "Reading", position: 2 },
      ],
      feeds: [
        {
          id: 10,
          url: "https://example.com/rust.xml",
          title: "Rust News",
          category_id: 2,
          position: 1,
        },
      ],
    });

    const first = await render(<App />);
    expect(
      [...first.container.querySelectorAll('[data-slot="breadcrumb-link"]')].map(
        (link) => link.textContent,
      ),
    ).toEqual(["Reading"]);
    expect(first.container.querySelector('[data-slot="breadcrumb-page"]')?.textContent).toBe(
      "Rust News",
    );
    expect(JSON.parse(localStorage.getItem("selection") ?? "null")).toEqual({
      kind: "feed",
      id: 10,
      title: "Rust News",
      categoryId: 2,
      categoryName: "Reading",
    });
    expect(api.GET).toHaveBeenCalledWith("/api/entries", {
      params: {
        query: {
          feed_id: 10,
          category_id: undefined,
          favorite: undefined,
          read: undefined,
          cursor: undefined,
        },
      },
    });
    first.unmount();

    localStorage.setItem(
      "selection",
      JSON.stringify({ kind: "category", id: 1, name: "Old News" }),
    );
    mockGets({ categories, feeds });

    const second = await render(<App />);
    expect(second.container.querySelector('[data-slot="breadcrumb-page"]')?.textContent).toBe(
      "News",
    );
    expect(JSON.parse(localStorage.getItem("selection") ?? "null")).toEqual({
      kind: "category",
      id: 1,
      name: "News",
    });
    second.unmount();
  });

  it("keeps a compact warning indicator when the sidebar is collapsed", async () => {
    mockGets({
      categories,
      feeds: [{ ...feeds[0], refresh_error_message: "could not fetch feed: timeout" }],
    });

    const { container } = await render(<App />);
    const warning = container.querySelector<HTMLButtonElement>(
      '[aria-label="Refresh failed: could not fetch feed: timeout"]',
    );
    expect(warning).not.toBeNull();
    expect(warning?.className).not.toContain("group-data-[collapsible=icon]:hidden");
    expect(warning?.querySelector("svg")?.getAttribute("class")).toContain(
      "group-data-[collapsible=icon]:hidden",
    );
    expect(warning?.querySelector("span")?.getAttribute("class")).toContain(
      "group-data-[collapsible=icon]:block",
    );
  });

  it("ignores a stale background feed reload after a newer refresh", async () => {
    const failedFeed = { ...feeds[0], refresh_error_message: "old error" };
    const cleanFeed = { ...feeds[0], refresh_error_message: null };
    let feedRequests = 0;
    let resolveBackground: (value: { data: unknown[] }) => void = () => {};
    vi.mocked(api.GET).mockImplementation(((path: string) => {
      if (path === "/api/categories") {
        return Promise.resolve({ data: categories });
      }
      if (path === "/api/feeds") {
        feedRequests++;
        if (feedRequests === 1) {
          return Promise.resolve({ data: [failedFeed] });
        }
        return new Promise((resolve) => {
          resolveBackground = resolve as (value: { data: unknown[] }) => void;
        });
      }
      if (path === "/api/entries") {
        return Promise.resolve({ data: { entries: [], next_cursor: null } });
      }
      return Promise.resolve({ data: undefined });
    }) as never);
    vi.mocked(api.POST).mockResolvedValue({ data: cleanFeed } as never);

    const { container } = await render(<App />);
    expect(container.querySelector('[aria-label="Refresh failed: old error"]')).not.toBeNull();

    await act(async () => {
      window.dispatchEvent(new Event("focus"));
    });
    const trigger = container.querySelector<HTMLButtonElement>(
      '[data-slot="sidebar-menu-sub-item"] button[aria-haspopup="menu"]',
    );
    await act(async () => {
      trigger?.click();
    });
    const refresh = [
      ...document.querySelectorAll<HTMLElement>('[data-slot="dropdown-menu-item"]'),
    ].find((item) => item.textContent === "Refresh");
    await act(async () => {
      refresh?.click();
    });
    await act(async () => {});
    expect(container.querySelector('[aria-label^="Refresh failed"]')).toBeNull();

    await act(async () => {
      resolveBackground({ data: [failedFeed] });
    });
    await act(async () => {});
    expect(container.querySelector('[aria-label^="Refresh failed"]')).toBeNull();
  });

  it("polls feeds while visible and refetches them on focus and visibility", async () => {
    vi.useFakeTimers();
    let visibility: DocumentVisibilityState = "visible";
    Object.defineProperty(document, "visibilityState", {
      configurable: true,
      get: () => visibility,
    });
    let currentFeeds: unknown[] = feeds;
    vi.mocked(api.GET).mockImplementation((async (path: string) => {
      if (path === "/api/categories") {
        return { data: categories };
      }
      if (path === "/api/feeds") {
        return { data: currentFeeds };
      }
      if (path === "/api/entries") {
        return { data: { entries: [], next_cursor: null } };
      }
      return { data: undefined };
    }) as never);

    try {
      const { container } = await render(<App />);
      expect(container.querySelector('[aria-label^="Refresh failed"]')).toBeNull();

      const failedFeed = {
        ...feeds[0],
        refresh_error_message: "could not fetch feed: timeout",
      };
      currentFeeds = [failedFeed];
      await act(async () => {
        vi.advanceTimersByTime(60_000);
      });
      await act(async () => {});
      expect(
        container.querySelector('[aria-label="Refresh failed: could not fetch feed: timeout"]'),
      ).not.toBeNull();

      vi.mocked(api.GET).mockClear();
      visibility = "hidden";
      await act(async () => {
        vi.advanceTimersByTime(60_000);
      });
      expect(api.GET).not.toHaveBeenCalledWith("/api/feeds");

      currentFeeds = feeds;
      visibility = "visible";
      await act(async () => {
        document.dispatchEvent(new Event("visibilitychange"));
      });
      await act(async () => {});
      expect(container.querySelector('[aria-label^="Refresh failed"]')).toBeNull();

      currentFeeds = [failedFeed];
      await act(async () => {
        window.dispatchEvent(new Event("focus"));
      });
      await act(async () => {});
      expect(
        container.querySelector('[aria-label="Refresh failed: could not fetch feed: timeout"]'),
      ).not.toBeNull();
    } finally {
      vi.useRealTimers();
      Reflect.deleteProperty(document, "visibilityState");
    }
  });

  it("shows only favorite entries from the sidebar", async () => {
    mockGets({ categories, feeds });

    const { container } = await render(<App />);

    const favoritesButton = [
      ...container.querySelectorAll<HTMLElement>('[data-slot="sidebar-menu-button"]'),
    ].find((button) => button.textContent?.includes("Favorites"));
    expect(favoritesButton).not.toBeUndefined();

    await act(async () => {
      favoritesButton?.click();
    });

    expect(api.GET).toHaveBeenCalledWith("/api/entries", {
      params: {
        query: {
          feed_id: undefined,
          category_id: undefined,
          favorite: true,
          read: undefined,
          cursor: undefined,
        },
      },
    });
    expect(container.querySelector('[data-slot="breadcrumb-page"]')?.textContent).toBe("Favorites");
  });
});
