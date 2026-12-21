// @vitest-environment jsdom

import { act } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Entries, type ReadFilter } from "@/components/entries";
import { api } from "@/src/api";
import type { Feed } from "@/src/feed-events";
import { relativeTime } from "@/src/relative-time";
import type { Selection } from "@/src/selection";
import { render } from "@/src/test/render";

vi.mock("@/src/api", () => ({
  api: {
    GET: vi.fn(),
    PATCH: vi.fn(),
  },
}));

const entries = [
  {
    id: 1,
    feed_id: 10,
    title: "First Entry",
    url: "https://example.com/first",
    author: "Jane",
    content: "<p>Hello <strong>world</strong></p>",
    published_at: "2025-12-01T10:00:00Z",
    read_at: null,
    favorite: false,
  },
];

const feeds = [
  {
    id: 10,
    url: "https://example.com/rust.xml",
    title: "Rust Blog",
    category_id: 2,
    position: 1,
  },
];

const categories = [{ id: 2, name: "News", position: 1 }];

function mockEntries(nextCursor: string | null = null) {
  vi.mocked(api.GET).mockResolvedValue({
    data: { entries, next_cursor: nextCursor },
  } as never);
}

function mockIntersectionObserver() {
  let callback: IntersectionObserverCallback | undefined;
  const observe = vi.fn();
  const disconnect = vi.fn();
  class MockIntersectionObserver {
    constructor(next: IntersectionObserverCallback) {
      callback = next;
    }
    observe = observe;
    disconnect = disconnect;
    unobserve = vi.fn();
    takeRecords = vi.fn(() => []);
    root = null;
    rootMargin = "";
    thresholds = [];
  }
  vi.stubGlobal("IntersectionObserver", MockIntersectionObserver);
  return {
    observe,
    disconnect,
    intersect: () => {
      act(() => {
        callback?.([{ isIntersecting: true } as IntersectionObserverEntry], {} as never);
      });
    },
  };
}

async function renderEntries(
  selection: Selection = { kind: "all" },
  onSelect: (selection: Selection) => void = vi.fn(),
  readFilter: ReadFilter = "all",
  options: { feeds?: Feed[]; onRefreshFeed?: (feed: Feed) => Promise<void> } = {},
) {
  const onRefreshFeed = options.onRefreshFeed ?? vi.fn().mockResolvedValue(undefined);
  const result = await render(
    <Entries
      selection={selection}
      onSelect={onSelect}
      feeds={options.feeds ?? feeds}
      categories={categories}
      readFilter={readFilter}
      onRefreshFeed={onRefreshFeed}
    />,
  );

  return { ...result, onSelect, onRefreshFeed };
}

afterEach(() => {
  vi.unstubAllGlobals();
  Reflect.deleteProperty(Element.prototype, "scrollIntoView");
});

describe("Entries", () => {
  it("lists the source, title and publishing time of every entry", async () => {
    mockEntries();

    const { container } = await renderEntries();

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
    expect(container.textContent).toContain("Rust Blog");
    expect(container.textContent).toContain("First Entry");

    const time = container.querySelector("time");
    expect(time?.getAttribute("datetime")).toBe("2025-12-01T10:00:00Z");
    expect(time?.textContent).toBe(relativeTime("2025-12-01T10:00:00Z"));
    expect(time?.className).toContain("hidden");
    expect(time?.className).toContain("md:inline");
  });

  it("shows unread entry titles bold and read entry titles normal", async () => {
    const readEntry = {
      ...entries[0],
      id: 2,
      title: "Read Entry",
      read_at: "2026-12-14T12:00:00Z",
    };
    vi.mocked(api.GET).mockResolvedValue({
      data: { entries: [...entries, readEntry], next_cursor: null },
    } as never);

    const { container } = await renderEntries();

    const title = (text: string) =>
      [...container.querySelectorAll("span")].find((span) => span.textContent === text);

    expect(title("First Entry")?.className).toContain("font-bold");
    expect(title("First Entry")?.className).not.toContain("font-normal");
    expect(title("Read Entry")?.className).toContain("font-normal");
    expect(title("Read Entry")?.className).not.toContain("font-bold");
  });

  it("shows a loading state instead of an empty list", async () => {
    vi.mocked(api.GET).mockReturnValue(new Promise(() => {}) as never);

    const { container } = await renderEntries();

    expect(container.querySelector('[data-slot="skeleton"]')).not.toBeNull();
    expect(container.textContent).not.toContain("No entries yet.");
  });

  it("shows the API's error body when the query fails", async () => {
    vi.mocked(api.GET).mockResolvedValue({
      error: { error: "database is locked" },
    } as never);

    const { container } = await renderEntries();

    expect(container.querySelector('[role="alert"]')?.textContent).toBe("database is locked");
    expect(container.querySelector('[data-slot="alert"]')).not.toBeNull();
  });

  it("shows an error when the request itself fails", async () => {
    vi.mocked(api.GET).mockRejectedValue(new Error("offline"));

    const { container } = await renderEntries();
    await act(async () => {});

    expect(container.querySelector('[role="alert"]')?.textContent).toBe("Could not load entries.");
  });

  it("shows an entry's content when it is clicked and hides it again", async () => {
    mockEntries();

    const { container } = await renderEntries();

    const row = container.querySelector<HTMLButtonElement>("button[aria-expanded]");
    expect(row?.getAttribute("aria-expanded")).toBe("false");

    await act(async () => {
      row?.click();
    });

    expect(row?.getAttribute("aria-expanded")).toBe("true");
    expect(container.textContent).toContain("Hello world");
    expect(container.textContent).toContain("https://example.com/first");
    expect(container.textContent).toContain("By: Jane");

    await act(async () => {
      row?.click();
    });

    expect(row?.getAttribute("aria-expanded")).toBe("false");
    expect(container.textContent).not.toContain("Hello world");
  });

  it("opens links inside entry content in a new window", async () => {
    vi.mocked(api.GET).mockResolvedValue({
      data: {
        entries: [
          {
            ...entries[0],
            content: '<p>See <a href="https://example.com/article">the article</a>.</p>',
          },
        ],
        next_cursor: null,
      },
    } as never);

    const { container } = await renderEntries();
    const row = container.querySelector<HTMLButtonElement>("button[aria-expanded]");
    await act(async () => {
      row?.click();
    });

    const link = container.querySelector<HTMLAnchorElement>(
      'article a[href="https://example.com/article"]',
    );
    expect(link?.getAttribute("target")).toBe("_blank");
    expect(link?.getAttribute("rel")).toBe("noopener noreferrer");
  });

  it("marks an entry as read when it is opened", async () => {
    mockEntries();
    const readEntry = { ...entries[0], read_at: "2026-12-14T12:00:00Z" };
    vi.mocked(api.PATCH).mockResolvedValue({ data: readEntry } as never);

    const { container } = await renderEntries();

    const row = container.querySelector<HTMLButtonElement>("button[aria-expanded]");
    await act(async () => {
      row?.click();
    });

    expect(api.PATCH).toHaveBeenCalledWith("/api/entries/{id}", {
      params: { path: { id: 1 } },
      body: { read: true },
    });
    expect(row?.getAttribute("aria-expanded")).toBe("true");

    // Collapsing and opening it again does not mark it read twice.
    await act(async () => {
      row?.click();
    });
    await act(async () => {
      row?.click();
    });

    expect(api.PATCH).toHaveBeenCalledTimes(1);
  });

  it("selects the entry's feed when its source is clicked", async () => {
    mockEntries();
    const onSelect = vi.fn();

    const { container } = await renderEntries({ kind: "all" }, onSelect);

    const source = container.querySelector<HTMLButtonElement>(
      'button[aria-label="Show entries from Rust Blog"]',
    );
    expect(source).not.toBeNull();

    await act(async () => {
      source?.click();
    });

    expect(onSelect).toHaveBeenCalledWith({
      kind: "feed",
      id: 10,
      title: "Rust Blog",
      categoryId: 2,
      categoryName: "News",
    });
  });

  it("scrolls the expanded entry into view", async () => {
    mockEntries();
    const scrollIntoView = vi.fn();
    Object.defineProperty(Element.prototype, "scrollIntoView", {
      configurable: true,
      value: scrollIntoView,
    });

    const { container } = await renderEntries();

    await act(async () => {
      container.querySelector<HTMLButtonElement>("button[aria-expanded]")?.click();
    });

    expect(scrollIntoView).toHaveBeenCalledWith({ block: "start", behavior: "instant" });
  });

  it("shows the stored refresh error above a failed feed and retries it", async () => {
    mockEntries();
    const onRefreshFeed = vi.fn().mockResolvedValue(undefined);
    const failedFeed = {
      ...feeds[0],
      refresh_error_message: "could not fetch feed: timeout",
    };

    const { container } = await renderEntries(
      { kind: "feed", id: 10, title: "Rust Blog", categoryId: 2, categoryName: "News" },
      vi.fn(),
      "all",
      { feeds: [failedFeed], onRefreshFeed },
    );

    expect(container.querySelector('[role="alert"]')?.textContent).toContain(
      "could not fetch feed: timeout",
    );
    const retry = [...container.querySelectorAll("button")].find(
      (button) => button.textContent === "Retry",
    );
    expect(retry).not.toBeUndefined();

    await act(async () => {
      retry?.click();
    });

    expect(onRefreshFeed).toHaveBeenCalledWith(failedFeed);
  });

  it("shows the refresh banner alongside an empty or failed entry list", async () => {
    vi.mocked(api.GET).mockResolvedValue({
      data: { entries: [], next_cursor: null },
    } as never);
    const failedFeed = {
      ...feeds[0],
      refresh_error_message: "could not fetch feed: gone",
    };

    const { container } = await renderEntries(
      { kind: "feed", id: 10, title: "Rust Blog", categoryId: 2, categoryName: "News" },
      vi.fn(),
      "all",
      { feeds: [failedFeed] },
    );

    expect(container.textContent).toContain("No entries yet.");
    expect(container.textContent).toContain("could not fetch feed: gone");
  });

  it("shows no aggregate refresh banner in category or all entries views", async () => {
    mockEntries();
    const failedFeed = {
      ...feeds[0],
      refresh_error_message: "could not fetch feed: timeout",
    };

    const allView = await renderEntries({ kind: "all" }, vi.fn(), "all", {
      feeds: [failedFeed],
    });
    expect(allView.container.textContent).not.toContain("could not fetch feed: timeout");
    expect(allView.container.querySelector('[role="alert"]')).toBeNull();

    const categoryView = await renderEntries(
      { kind: "category", id: 2, name: "News" },
      vi.fn(),
      "all",
      { feeds: [failedFeed] },
    );
    expect(categoryView.container.textContent).not.toContain("could not fetch feed: timeout");
    expect(categoryView.container.querySelector('[role="alert"]')).toBeNull();
  });

  it("asks for the selected feed's or category's entries", async () => {
    mockEntries();

    await renderEntries({
      kind: "feed",
      id: 10,
      title: "Rust Blog",
      categoryId: 1,
      categoryName: "News",
    });
    expect(api.GET).toHaveBeenLastCalledWith("/api/entries", {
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

    await renderEntries({ kind: "category", id: 1, name: "News" });
    expect(api.GET).toHaveBeenLastCalledWith("/api/entries", {
      params: {
        query: {
          feed_id: undefined,
          category_id: 1,
          favorite: undefined,
          read: undefined,
          cursor: undefined,
        },
      },
    });

    await renderEntries({ kind: "favorites" });
    expect(api.GET).toHaveBeenLastCalledWith("/api/entries", {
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
  });

  it("asks for read or unread entries when filtered", async () => {
    mockEntries();

    await renderEntries({ kind: "all" }, vi.fn(), "unread");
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

    await renderEntries({ kind: "all" }, vi.fn(), "read");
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

  it("opens an entry's article url in a new window from its Link button", async () => {
    mockEntries();
    const { container } = await renderEntries();

    const link = container.querySelector<HTMLAnchorElement>('a[href="https://example.com/first"]');
    expect(link?.getAttribute("href")).toBe("https://example.com/first");
    expect(link?.getAttribute("target")).toBe("_blank");
    expect(link?.getAttribute("rel")).toBe("noreferrer");
    expect(link?.className).toContain("hidden");
    expect(link?.className).toContain("md:flex");
  });

  it("orders the star, source, link, and title in each row", async () => {
    mockEntries();
    const { container } = await renderEntries();

    const precedes = (a: Element | null, b: Element | null) =>
      a !== null &&
      b !== null &&
      (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0;
    const star = container.querySelector('button[aria-label="Add to favorites"]');
    const source = container.querySelector('button[aria-label="Show entries from Rust Blog"]');
    const link = container.querySelector('a[href="https://example.com/first"]');
    const title = container.querySelector("button[aria-expanded]");

    expect(precedes(star, source)).toBe(true);
    expect(precedes(source, link)).toBe(true);
    expect(precedes(link, title)).toBe(true);
  });

  it("reserves the link slot when an entry has no url", async () => {
    vi.mocked(api.GET).mockResolvedValue({
      data: { entries: [{ ...entries[0], url: null }], next_cursor: null },
    } as never);
    const { container } = await renderEntries();

    expect(container.querySelector('a[href="https://example.com/first"]')).toBeNull();
    const spacer = container.querySelector<HTMLSpanElement>('span[aria-hidden="true"]');
    expect(spacer?.className).toContain("size-4");
    expect(spacer?.className).toContain("hidden");
  });

  it("marks an entry as a favorite when its star is clicked", async () => {
    mockEntries();
    vi.mocked(api.PATCH).mockResolvedValue({
      data: { ...entries[0], favorite: true },
    } as never);

    const { container } = await renderEntries();

    const star = container.querySelector<HTMLButtonElement>(
      'button[aria-label="Add to favorites"]',
    );
    expect(star?.getAttribute("aria-pressed")).toBe("false");

    await act(async () => {
      star?.click();
    });

    expect(api.PATCH).toHaveBeenCalledWith("/api/entries/{id}", {
      params: { path: { id: 1 } },
      body: { favorite: true },
    });
    const starred = container.querySelector<HTMLButtonElement>(
      'button[aria-label="Remove from favorites"]',
    );
    expect(starred?.getAttribute("aria-pressed")).toBe("true");
  });

  it("removes an entry from the favorites list when it is unfavorited", async () => {
    const favorite = { ...entries[0], favorite: true };
    vi.mocked(api.GET).mockResolvedValue({
      data: { entries: [favorite], next_cursor: null },
    } as never);
    vi.mocked(api.PATCH).mockResolvedValue({
      data: { ...favorite, favorite: false },
    } as never);

    const { container } = await renderEntries({ kind: "favorites" });

    const star = container.querySelector<HTMLButtonElement>(
      'button[aria-label="Remove from favorites"]',
    );
    await act(async () => {
      star?.click();
    });

    expect(api.PATCH).toHaveBeenCalledWith("/api/entries/{id}", {
      params: { path: { id: 1 } },
      body: { favorite: false },
    });
    expect(container.textContent).toContain("No favorite entries yet.");
    expect(container.querySelector('[data-slot="empty"]')).not.toBeNull();
  });

  it("shows the API's error when a favorite cannot be updated", async () => {
    mockEntries();
    vi.mocked(api.PATCH).mockResolvedValue({
      error: { error: "database is locked" },
    } as never);

    const { container } = await renderEntries();

    await act(async () => {
      container.querySelector<HTMLButtonElement>('button[aria-label="Add to favorites"]')?.click();
    });

    expect(container.querySelector('[role="alert"]')?.textContent).toBe("database is locked");
  });

  it("loads the next page when the end of the list is reached", async () => {
    const observer = mockIntersectionObserver();
    const second = {
      ...entries[0],
      id: 2,
      title: "Second Entry",
      published_at: "2025-11-01T10:00:00Z",
    };
    vi.mocked(api.GET)
      .mockResolvedValueOnce({ data: { entries, next_cursor: "next-page" } } as never)
      .mockResolvedValueOnce({ data: { entries: [second], next_cursor: null } } as never);

    const { container } = await renderEntries();

    expect(container.textContent).toContain("First Entry");
    expect(container.textContent).not.toContain("Second Entry");
    expect(observer.observe).toHaveBeenCalledTimes(1);

    observer.intersect();
    await act(async () => {});

    expect(api.GET).toHaveBeenLastCalledWith("/api/entries", {
      params: {
        query: {
          feed_id: undefined,
          category_id: undefined,
          favorite: undefined,
          read: undefined,
          cursor: "next-page",
        },
      },
    });
    expect(container.textContent).toContain("First Entry");
    expect(container.textContent).toContain("Second Entry");
    expect(container.querySelector('[aria-label="Loading more entries"]')).toBeNull();
    expect(observer.disconnect).toHaveBeenCalled();
  });

  it("keeps the loaded entries when loading more fails and retries", async () => {
    const observer = mockIntersectionObserver();
    const second = { ...entries[0], id: 2, title: "Second Entry" };
    vi.mocked(api.GET)
      .mockResolvedValueOnce({ data: { entries, next_cursor: "next-page" } } as never)
      .mockResolvedValueOnce({ error: { error: "database is locked" } } as never)
      .mockResolvedValueOnce({ data: { entries: [second], next_cursor: null } } as never);

    const { container } = await renderEntries();

    observer.intersect();
    await act(async () => {});

    expect(container.textContent).toContain("First Entry");
    expect(container.querySelector('[role="alert"]')?.textContent).toContain("database is locked");

    const retry = [...container.querySelectorAll("button")].find(
      (button) => button.textContent === "Retry",
    );
    await act(async () => {
      retry?.click();
    });

    expect(container.textContent).toContain("Second Entry");
    expect(container.querySelector('[role="alert"]')).toBeNull();
  });
});
