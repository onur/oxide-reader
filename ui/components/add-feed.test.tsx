// @vitest-environment jsdom

import { act } from "react";
import { describe, expect, it, vi } from "vitest";
import { AddFeed } from "@/components/add-feed";
import { NavCategories } from "@/components/nav-categories";
import { SidebarProvider } from "@/components/ui/sidebar";
import { api } from "@/src/api";
import { LibraryProvider } from "@/src/library-provider";
import { mockGets } from "@/src/test/api";
import { changeValue } from "@/src/test/dom";
import { render } from "@/src/test/render";

vi.mock("@/src/api", () => ({
  api: {
    GET: vi.fn(),
    POST: vi.fn(),
    PATCH: vi.fn(),
    DELETE: vi.fn(),
  },
}));

const categories = [
  { id: 0, name: "Uncategorized", position: 1 },
  { id: 1, name: "News", position: 2 },
];

async function openDialog(container: HTMLElement) {
  const addFeed = [...container.querySelectorAll("button")].find(
    (button) => button.textContent === "Add a feed",
  );
  expect(addFeed).not.toBeNull();

  await act(async () => {
    addFeed?.click();
  });
  await act(async () => {});
}

describe("AddFeed", () => {
  it("opens the add feed dialog and lists the categories", async () => {
    vi.mocked(api.GET).mockResolvedValue({ data: categories } as never);

    const { container } = await render(
      <SidebarProvider>
        <AddFeed />
      </SidebarProvider>,
    );

    await openDialog(container);

    expect(api.GET).toHaveBeenCalledWith("/api/categories");
    expect(document.body.textContent).toContain("Add a feed");
    expect(document.querySelector<HTMLInputElement>('input[aria-label="Feed url"]')).not.toBeNull();
    expect(document.querySelector('[aria-label="Category"]')?.textContent).toContain(
      "Uncategorized",
    );
    expect(document.querySelectorAll('[data-slot="field"]')).toHaveLength(2);
  });

  it("adds a feed with its url and category", async () => {
    vi.mocked(api.GET).mockResolvedValue({ data: categories } as never);
    vi.mocked(api.POST).mockResolvedValue({ data: undefined } as never);

    const { container } = await render(
      <SidebarProvider>
        <AddFeed />
      </SidebarProvider>,
    );

    await openDialog(container);

    const input = document.querySelector<HTMLInputElement>('input[aria-label="Feed url"]');
    expect(input).not.toBeNull();

    await act(async () => {
      if (input) {
        changeValue(input, " https://example.com/feed.xml ");
      }
    });

    await act(async () => {
      document
        .querySelector("form")
        ?.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    });

    expect(api.POST).toHaveBeenCalledWith("/api/feeds", {
      body: { url: "https://example.com/feed.xml", category_id: 0 },
    });
  });

  it("shows a successfully added feed in its category", async () => {
    mockGets({ categories });
    const created = {
      id: 1,
      url: "https://example.com/feed.xml",
      title: "Example Feed",
      site_url: "https://example.com",
      description: null,
      category_id: 0,
      refresh_interval: null,
      user_agent: null,
      favicon: null,
      favicon_mime_type: null,
      position: 1,
    };
    vi.mocked(api.POST).mockResolvedValue({ data: created } as never);

    const { container } = await render(
      <LibraryProvider>
        <SidebarProvider>
          <NavCategories selection={{ kind: "all" }} onSelect={vi.fn()} />
        </SidebarProvider>
      </LibraryProvider>,
    );
    await act(async () => {});

    await openDialog(container);

    const input = document.querySelector<HTMLInputElement>('input[aria-label="Feed url"]');

    await act(async () => {
      if (input) {
        changeValue(input, created.url);
      }
    });

    await act(async () => {
      document
        .querySelector("form")
        ?.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    });

    expect(api.POST).toHaveBeenCalledWith("/api/feeds", {
      body: { url: created.url, category_id: 0 },
    });
    expect(container.querySelector('[data-slot="sidebar-menu-sub-item"]')?.textContent).toBe(
      "Example Feed",
    );
  });

  it("shows the error when the feed cannot be added", async () => {
    vi.mocked(api.GET).mockResolvedValue({ data: categories } as never);
    vi.mocked(api.POST).mockResolvedValue({
      error: { error: "a feed with that URL already exists" },
    } as never);

    const { container } = await render(
      <SidebarProvider>
        <AddFeed />
      </SidebarProvider>,
    );

    await openDialog(container);

    const input = document.querySelector<HTMLInputElement>('input[aria-label="Feed url"]');

    await act(async () => {
      if (input) {
        changeValue(input, "https://example.com/feed.xml");
      }
    });

    await act(async () => {
      document
        .querySelector("form")
        ?.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    });

    expect(document.body.textContent).toContain("a feed with that URL already exists");
    expect(document.querySelector('[data-slot="alert"]')?.textContent).toContain(
      "a feed with that URL already exists",
    );
  });
});
