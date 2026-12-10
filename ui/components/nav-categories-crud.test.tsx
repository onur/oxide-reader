// @vitest-environment jsdom

import { act } from "react";
import { describe, expect, it, vi } from "vitest";
import { api } from "@/src/api";
import type { Selection } from "@/src/selection";
import { mockGets } from "@/src/test/api";
import { changeValue } from "@/src/test/dom";
import { categories, categoryItems, feed, renderNav } from "@/src/test/nav-categories";

vi.mock("@/src/api", () => ({
  api: {
    GET: vi.fn(),
    POST: vi.fn(),
    PATCH: vi.fn(),
    DELETE: vi.fn(),
  },
}));

describe("NavCategories CRUD", () => {
  it("adds a category through the name dialog", async () => {
    mockGets();
    const created = { id: 1, name: "News", position: 1 };
    vi.mocked(api.POST).mockResolvedValue({ data: created } as never);

    const { container } = await renderNav();

    await act(async () => {});

    const addButton = [...container.querySelectorAll("button")].find(
      (button) => button.textContent === "Add category",
    );
    expect(addButton).not.toBeNull();

    await act(async () => {
      addButton?.click();
    });

    const input = document.querySelector<HTMLInputElement>('input[aria-label="Category name"]');
    expect(input).not.toBeNull();

    await act(async () => {
      if (input) {
        changeValue(input, "News");
      }
    });

    const form = document.querySelector("form");
    await act(async () => {
      form?.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    });

    expect(api.POST).toHaveBeenCalledWith("/api/categories", { body: { name: "News" } });
    expect(container.textContent).toContain("News");
  });

  it("renames and deletes a category from the row menu", async () => {
    mockGets({ categories: [categories[0]] });
    vi.mocked(api.PATCH).mockResolvedValue({
      data: { id: 1, name: "Updates", position: 1 },
    } as never);
    vi.mocked(api.DELETE).mockResolvedValue({ data: undefined } as never);

    const { container } = await renderNav();

    await act(async () => {});

    const trigger = container.querySelector<HTMLButtonElement>('button[aria-haspopup="menu"]');
    expect(trigger).not.toBeNull();

    await act(async () => {
      trigger?.click();
    });

    const rename = [
      ...document.querySelectorAll<HTMLElement>('[data-slot="dropdown-menu-item"]'),
    ].find((item) => item.textContent === "Rename");
    expect(rename).not.toBeUndefined();

    await act(async () => {
      rename?.click();
    });

    const input = document.querySelector<HTMLInputElement>('input[aria-label="Category name"]');
    expect(input?.value).toBe("News");

    await act(async () => {
      if (input) {
        changeValue(input, "Updates");
      }
    });

    await act(async () => {
      document
        .querySelector("form")
        ?.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    });

    expect(api.PATCH).toHaveBeenCalledWith("/api/categories/{id}", {
      params: { path: { id: 1 } },
      body: { name: "Updates" },
    });
    expect(container.textContent).toContain("Updates");

    await act(async () => {
      trigger?.click();
    });

    const remove = [
      ...document.querySelectorAll<HTMLElement>('[data-slot="dropdown-menu-item"]'),
    ].find((item) => item.textContent === "Delete");
    expect(remove).not.toBeUndefined();

    await act(async () => {
      remove?.click();
    });

    expect(api.DELETE).not.toHaveBeenCalled();
    expect(document.querySelector('[data-slot="alert-dialog-content"]')).not.toBeNull();
    expect(document.body.textContent).toContain(
      'The category "Updates" will be permanently deleted',
    );

    const confirm = document.querySelector<HTMLButtonElement>('[data-slot="alert-dialog-action"]');
    expect(confirm).not.toBeNull();

    await act(async () => {
      confirm?.click();
    });

    expect(api.DELETE).toHaveBeenCalledWith("/api/categories/{id}", {
      params: { path: { id: 1 } },
    });
    expect(container.textContent).not.toContain("Updates");
  });

  it("moves a category's feeds to Uncategorized when the category is deleted", async () => {
    const uncategorized = { id: 0, name: "Uncategorized", position: 1 };
    mockGets({
      categories: [uncategorized, categories[0]],
      feeds: [
        {
          id: 10,
          url: "https://example.com/news.xml",
          title: "News Feed",
          category_id: 1,
          position: 1,
        },
      ],
    });
    vi.mocked(api.DELETE).mockResolvedValue({ data: undefined } as never);

    const { container } = await renderNav();

    await act(async () => {});

    const news = categoryItems(container)[1];
    const trigger = news.querySelector<HTMLButtonElement>('button[aria-haspopup="menu"]');
    expect(trigger).not.toBeNull();

    await act(async () => {
      trigger?.click();
    });

    const remove = [
      ...document.querySelectorAll<HTMLElement>('[data-slot="dropdown-menu-item"]'),
    ].find((item) => item.textContent === "Delete");
    expect(remove).not.toBeUndefined();

    await act(async () => {
      remove?.click();
    });

    const confirm = document.querySelector<HTMLButtonElement>('[data-slot="alert-dialog-action"]');
    expect(confirm).not.toBeNull();

    await act(async () => {
      confirm?.click();
    });

    expect(api.DELETE).toHaveBeenCalledWith("/api/categories/{id}", {
      params: { path: { id: 1 } },
    });

    const [remaining] = categoryItems(container);
    expect(remaining.textContent).toContain("Uncategorized");
    expect(remaining.textContent).toContain("News Feed");
  });

  it("edits a feed from its row menu", async () => {
    const detailedFeed = {
      ...feed,
      description: "Old description",
      site_url: "https://example.com",
      refresh_interval: 60,
      user_agent: null,
    };
    mockGets({ categories: [categories[0]], feeds: [detailedFeed] });
    const updated = {
      ...detailedFeed,
      title: "Rust Updates",
      description: "New description",
      site_url: "https://example.com/new",
      refresh_interval: 30,
    };
    vi.mocked(api.PATCH).mockResolvedValue({ data: updated } as never);
    const onSelect = vi.fn();
    const selection: Selection = {
      kind: "feed",
      id: 10,
      title: "Rust Blog",
      categoryId: 1,
      categoryName: "News",
    };

    const { container } = await renderNav(selection, onSelect);

    await act(async () => {});

    const trigger = container.querySelector<HTMLButtonElement>(
      '[data-slot="sidebar-menu-sub-item"] button[aria-haspopup="menu"]',
    );
    expect(trigger).not.toBeNull();
    expect(trigger?.className).toContain("right-1");
    expect(trigger?.className).not.toContain("-right-5");
    expect(trigger?.className).toContain("peer-hover/menu-button:opacity-100");
    expect(trigger?.className).toContain("hover:opacity-100");
    expect(trigger?.className).not.toContain("group-hover/menu-item:opacity-100");
    const categoryTrigger = container.querySelector<HTMLButtonElement>(
      '[data-slot="sidebar-menu-item"] > button[aria-haspopup="menu"]',
    );
    expect(categoryTrigger?.className).toContain("peer-hover/menu-button:opacity-100");
    expect(categoryTrigger?.className).toContain("hover:opacity-100");
    expect(categoryTrigger?.className).not.toContain("group-hover/menu-item:opacity-100");
    expect(
      container.querySelector(
        '[data-slot="sidebar-menu-sub-item"] [data-slot="sidebar-menu-button"]',
      )?.className,
    ).toContain("group-has-data-[sidebar=menu-action]/menu-item:pr-8");
    expect(container.querySelector('[data-slot="sidebar-menu-sub"]')?.className).toContain("pr-0");

    await act(async () => {
      trigger?.click();
    });

    const edit = [
      ...document.querySelectorAll<HTMLElement>('[data-slot="dropdown-menu-item"]'),
    ].find((item) => item.textContent === "Edit");
    expect(edit).not.toBeUndefined();

    await act(async () => {
      edit?.click();
    });

    const name = document.querySelector<HTMLInputElement>('input[aria-label="Feed name"]');
    const description = document.querySelector<HTMLTextAreaElement>(
      'textarea[aria-label="Feed description"]',
    );
    const siteUrl = document.querySelector<HTMLInputElement>('input[aria-label="Site url"]');
    const interval = document.querySelector<HTMLElement>('[aria-label="Refresh interval"]');
    expect(name?.value).toBe("Rust Blog");
    expect(description?.value).toBe("Old description");
    expect(siteUrl?.value).toBe("https://example.com");
    expect(interval?.textContent).toContain("Every hour");

    await act(async () => {
      if (name) {
        changeValue(name, "Rust Updates");
      }
      if (description) {
        changeValue(description, "New description");
      }
      if (siteUrl) {
        changeValue(siteUrl, "https://example.com/new");
      }
    });

    await act(async () => {
      interval?.click();
    });

    const option = [...document.querySelectorAll<HTMLElement>('[data-slot="select-item"]')].find(
      (item) => item.textContent === "Every 30 minutes",
    );
    expect(option).not.toBeUndefined();

    await act(async () => {
      option?.click();
    });

    await act(async () => {
      document
        .querySelector('[data-slot="dialog-content"] form')
        ?.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    });

    expect(api.PATCH).toHaveBeenCalledWith("/api/feeds/{id}", {
      params: { path: { id: 10 } },
      body: {
        title: "Rust Updates",
        description: "New description",
        site_url: "https://example.com/new",
        refresh_interval: 30,
      },
    });
    expect(container.textContent).toContain("Rust Updates");
    expect(container.textContent).not.toContain("Rust Blog");
    expect(onSelect).toHaveBeenCalledWith({
      kind: "feed",
      id: 10,
      title: "Rust Updates",
      categoryId: 1,
      categoryName: "News",
    });
  });

  it("appends a feed moved to another category in the sidebar", async () => {
    mockGets({ categories: [categories[0], categories[1]], feeds: [feed] });
    vi.mocked(api.PATCH).mockResolvedValue({
      data: { ...feed, category_id: 2 },
    } as never);

    const { container } = await renderNav();

    await act(async () => {});

    const trigger = container.querySelector<HTMLButtonElement>(
      '[data-slot="sidebar-menu-sub-item"] button[aria-haspopup="menu"]',
    );
    await act(async () => {
      trigger?.click();
    });
    const edit = [
      ...document.querySelectorAll<HTMLElement>('[data-slot="dropdown-menu-item"]'),
    ].find((item) => item.textContent === "Edit");
    await act(async () => {
      edit?.click();
    });

    const categoryTrigger = document.querySelector<HTMLElement>(
      '[data-slot="dialog-content"] [aria-label="Category"]',
    );
    await act(async () => {
      categoryTrigger?.click();
    });
    const option = [...document.querySelectorAll<HTMLElement>('[data-slot="select-item"]')].find(
      (item) => item.textContent === "Tech",
    );
    expect(option).not.toBeUndefined();
    await act(async () => {
      option?.click();
    });

    await act(async () => {
      document
        .querySelector('[data-slot="dialog-content"] form')
        ?.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    });

    expect(api.PATCH).toHaveBeenCalledWith("/api/feeds/{id}", {
      params: { path: { id: 10 } },
      body: { category_id: 2 },
    });
    const [news, tech] = categoryItems(container);
    expect(news.textContent).not.toContain("Rust Blog");
    expect(tech.textContent).toContain("Rust Blog");
  });

  it("shows an error and keeps the edit dialog open when saving a feed fails", async () => {
    mockGets({
      categories: [categories[0]],
      feeds: [feed],
    });
    vi.mocked(api.PATCH).mockResolvedValue({
      error: { error: "could not parse feed: nope" },
    } as never);

    const { container } = await renderNav();

    await act(async () => {});

    const trigger = container.querySelector<HTMLButtonElement>(
      '[data-slot="sidebar-menu-sub-item"] button[aria-haspopup="menu"]',
    );
    await act(async () => {
      trigger?.click();
    });
    const edit = [
      ...document.querySelectorAll<HTMLElement>('[data-slot="dropdown-menu-item"]'),
    ].find((item) => item.textContent === "Edit");
    await act(async () => {
      edit?.click();
    });

    const name = document.querySelector<HTMLInputElement>('input[aria-label="Feed name"]');
    await act(async () => {
      if (name) {
        changeValue(name, "Rust Updates");
      }
    });
    await act(async () => {
      document
        .querySelector('[data-slot="dialog-content"] form')
        ?.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    });

    expect(document.body.textContent).toContain("could not parse feed: nope");
    expect(document.querySelector('[data-slot="dialog-content"]')).not.toBeNull();
  });

  it("recovers when updating a feed rejects", async () => {
    mockGets({
      categories: [categories[0]],
      feeds: [feed],
    });
    vi.mocked(api.PATCH).mockRejectedValue(new Error("network down"));

    const { container } = await renderNav();

    await act(async () => {});

    const trigger = container.querySelector<HTMLButtonElement>(
      '[data-slot="sidebar-menu-sub-item"] button[aria-haspopup="menu"]',
    );
    await act(async () => {
      trigger?.click();
    });
    const edit = [
      ...document.querySelectorAll<HTMLElement>('[data-slot="dropdown-menu-item"]'),
    ].find((item) => item.textContent === "Edit");
    await act(async () => {
      edit?.click();
    });

    const name = document.querySelector<HTMLInputElement>('input[aria-label="Feed name"]');
    await act(async () => {
      if (name) {
        changeValue(name, "Rust Updates");
      }
    });
    await act(async () => {
      document
        .querySelector('[data-slot="dialog-content"] form')
        ?.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    });

    expect(document.body.textContent).toContain("Could not update the feed.");
    const save = [...document.querySelectorAll<HTMLButtonElement>("button")].find(
      (button) => button.textContent === "Save",
    );
    expect(save?.disabled).toBe(false);
  });

  it("refreshes a feed from its row menu", async () => {
    mockGets({ categories: [categories[0]], feeds: [feed] });
    const refreshed = { ...feed, refresh_error_message: null };
    vi.mocked(api.POST).mockResolvedValue({ data: refreshed } as never);

    const { container } = await renderNav();
    await act(async () => {});

    const trigger = container.querySelector<HTMLButtonElement>(
      '[data-slot="sidebar-menu-sub-item"] button[aria-haspopup="menu"]',
    );
    await act(async () => {
      trigger?.click();
    });

    const refresh = [
      ...document.querySelectorAll<HTMLElement>('[data-slot="dropdown-menu-item"]'),
    ].find((item) => item.textContent === "Refresh");
    expect(refresh).not.toBeUndefined();

    await act(async () => {
      refresh?.click();
    });

    expect(api.POST).toHaveBeenCalledWith("/api/feeds/{id}/refresh", {
      params: { path: { id: 10 } },
    });
  });

  it("shows the error when a feed cannot be refreshed and updates its warning", async () => {
    const failed = { ...feed, refresh_error_message: "could not fetch feed: boom" };
    let currentFeeds = [feed];
    vi.mocked(api.GET).mockImplementation((async (path: string) => {
      if (path === "/api/categories") {
        return { data: [categories[0]] };
      }
      if (path === "/api/feeds") {
        return { data: currentFeeds };
      }
      if (path === "/api/entries") {
        return { data: { entries: [], next_cursor: null } };
      }
      return { data: undefined };
    }) as never);
    vi.mocked(api.POST).mockResolvedValue({
      error: { error: "could not fetch feed: boom" },
    } as never);

    const { container } = await renderNav();
    await act(async () => {});

    const trigger = container.querySelector<HTMLButtonElement>(
      '[data-slot="sidebar-menu-sub-item"] button[aria-haspopup="menu"]',
    );
    await act(async () => {
      trigger?.click();
    });
    const refresh = [
      ...document.querySelectorAll<HTMLElement>('[data-slot="dropdown-menu-item"]'),
    ].find((item) => item.textContent === "Refresh");
    currentFeeds = [failed];
    await act(async () => {
      refresh?.click();
    });
    await act(async () => {});

    expect(container.textContent).toContain("could not fetch feed: boom");
    expect(
      container.querySelector('[aria-label="Refresh failed: could not fetch feed: boom"]'),
    ).not.toBeNull();
  });

  it("clears a feed's warning when a manual refresh succeeds", async () => {
    mockGets({
      categories: [categories[0]],
      feeds: [{ ...feed, refresh_error_message: "could not fetch feed: boom" }],
    });
    vi.mocked(api.POST).mockResolvedValue({
      data: { ...feed, refresh_error_message: null },
    } as never);

    const { container } = await renderNav();
    await act(async () => {});

    expect(container.querySelector('[aria-label^="Refresh failed"]')).not.toBeNull();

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
  });

  it("deletes a feed from its row menu", async () => {
    mockGets({ categories: [categories[0]], feeds: [feed] });
    vi.mocked(api.DELETE).mockResolvedValue({ data: undefined } as never);
    const onSelect = vi.fn();
    const selection: Selection = {
      kind: "feed",
      id: 10,
      title: "Rust Blog",
      categoryId: 1,
      categoryName: "News",
    };

    const { container } = await renderNav(selection, onSelect);

    await act(async () => {});

    const trigger = container.querySelector<HTMLButtonElement>(
      '[data-slot="sidebar-menu-sub-item"] button[aria-haspopup="menu"]',
    );
    await act(async () => {
      trigger?.click();
    });

    const remove = [
      ...document.querySelectorAll<HTMLElement>('[data-slot="dropdown-menu-item"]'),
    ].find((item) => item.textContent === "Delete");
    expect(remove).not.toBeUndefined();

    await act(async () => {
      remove?.click();
    });

    expect(api.DELETE).not.toHaveBeenCalled();
    expect(document.querySelector('[data-slot="alert-dialog-content"]')).not.toBeNull();
    expect(document.body.textContent).toContain(
      'The feed "Rust Blog" and its entries will be permanently deleted',
    );

    const confirm = document.querySelector<HTMLButtonElement>('[data-slot="alert-dialog-action"]');
    expect(confirm).not.toBeNull();

    await act(async () => {
      confirm?.click();
    });

    expect(api.DELETE).toHaveBeenCalledWith("/api/feeds/{id}", {
      params: { path: { id: 10 } },
    });
    expect(container.textContent).not.toContain("Rust Blog");
    expect(onSelect).toHaveBeenCalledWith({ kind: "category", id: 1, name: "News" });
  });

  it("does not offer to delete the Uncategorized category", async () => {
    mockGets({ categories: [{ id: 0, name: "Uncategorized", position: 1 }] });

    const { container } = await renderNav();

    await act(async () => {});

    const trigger = container.querySelector<HTMLButtonElement>('button[aria-haspopup="menu"]');
    expect(trigger).not.toBeNull();

    await act(async () => {
      trigger?.click();
    });

    const items = [
      ...document.querySelectorAll<HTMLElement>('[data-slot="dropdown-menu-item"]'),
    ].map((item) => item.textContent);
    expect(items).toContain("Rename");
    expect(items).not.toContain("Delete");
  });
});
