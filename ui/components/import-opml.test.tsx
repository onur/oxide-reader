// @vitest-environment jsdom

import { act } from "react";
import { describe, expect, it, vi } from "vitest";
import { ImportOpml } from "@/components/import-opml";
import { NavCategories } from "@/components/nav-categories";
import { SidebarProvider } from "@/components/ui/sidebar";
import { api } from "@/src/api";
import { LibraryProvider } from "@/src/library-provider";
import { mockGets } from "@/src/test/api";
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

const importedCategory = { id: 2, name: "Tech", position: 3 };

const importedFeed = {
  id: 1,
  url: "https://example.com/feed.xml",
  title: "Example Feed",
  site_url: "https://example.com",
  description: null,
  category_id: 2,
  refresh_interval: null,
  user_agent: null,
  favicon: null,
  favicon_mime_type: null,
  position: 1,
};

async function openDialog(container: HTMLElement) {
  const button = [...container.querySelectorAll("button")].find(
    (element) => element.textContent === "Import OPML",
  );
  expect(button).not.toBeNull();
  await act(async () => {
    button?.click();
  });
  await act(async () => {});
}

async function chooseFile(xml: string) {
  const input = document.querySelector<HTMLInputElement>('input[aria-label="OPML file"]');
  expect(input).not.toBeNull();
  expect(input?.accept).toBe(".opml,.xml");
  const file = new File([xml], "feeds.opml", { type: "application/xml" });
  Object.defineProperty(input, "files", { value: [file], configurable: true });
  await act(async () => {
    input?.dispatchEvent(new Event("change", { bubbles: true }));
  });
}

async function submit() {
  await act(async () => {
    document
      .querySelector("form")
      ?.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
  });
}

describe("ImportOpml", () => {
  it("shows a pending state and then the import summary and failed feeds", async () => {
    mockGets({ categories });
    let resolvePost!: (value: unknown) => void;
    vi.mocked(api.POST).mockReturnValue(
      new Promise((resolve) => {
        resolvePost = resolve;
      }) as never,
    );

    const { container } = await render(
      <LibraryProvider>
        <SidebarProvider>
          <NavCategories selection={{ kind: "all" }} onSelect={vi.fn()} />
        </SidebarProvider>
      </LibraryProvider>,
    );
    await act(async () => {});

    await openDialog(container);
    expect(document.querySelector('input[aria-label="OPML file"]')).not.toBeNull();
    const importButton = document.querySelector<HTMLButtonElement>('button[type="submit"]');
    expect(importButton?.disabled).toBe(true);

    const xml = '<?xml version="1.0"?><opml version="2.0"><body></body></opml>';
    await chooseFile(xml);
    await submit();

    expect(api.POST).toHaveBeenCalledWith("/api/opml/import", {
      body: xml,
      headers: { "Content-Type": "application/xml" },
    });
    expect(importButton?.textContent).toBe("Importing…");
    expect(importButton?.disabled).toBe(true);

    await act(async () => {
      resolvePost({
        data: {
          imported: [importedFeed],
          skipped: ["https://existing.example/feed.xml"],
          failed: [
            {
              url: "https://broken.example/feed.xml",
              reason: "could not parse feed: invalid XML",
            },
          ],
          created_categories: [importedCategory],
        },
      });
    });

    const summary = document.querySelector('[data-slot="import-summary"]');
    expect(summary?.textContent).toContain("Imported 1, skipped 1, failed 1.");
    expect(summary?.textContent).toContain("https://broken.example/feed.xml");
    expect(summary?.textContent).toContain("could not parse feed: invalid XML");
    expect(container.querySelector('[data-slot="sidebar-menu-sub-item"]')?.textContent).toBe(
      "Example Feed",
    );
    const techCategory = [...container.querySelectorAll('[data-slot="sidebar-menu-item"]')].find(
      (item) => item.textContent?.includes("Tech"),
    );
    expect(techCategory?.textContent).toContain("Example Feed");
  });

  it("shows the validation error returned by the API", async () => {
    vi.mocked(api.POST).mockResolvedValue({
      error: { error: "malformed OPML XML" },
    } as never);

    const { container } = await render(
      <SidebarProvider>
        <ImportOpml />
      </SidebarProvider>,
    );

    await openDialog(container);
    await chooseFile("<opml>");
    await submit();

    expect(document.querySelector('[data-slot="alert"]')?.textContent).toContain(
      "malformed OPML XML",
    );
    expect(document.querySelector('[data-slot="import-summary"]')).toBeNull();
  });

  it("clears the previous summary when another import fails", async () => {
    vi.mocked(api.POST)
      .mockResolvedValueOnce({
        data: { imported: [], skipped: [], failed: [], created_categories: [] },
      } as never)
      .mockResolvedValueOnce({
        error: { error: "malformed OPML XML" },
      } as never);

    const { container } = await render(
      <SidebarProvider>
        <ImportOpml />
      </SidebarProvider>,
    );

    await openDialog(container);
    await chooseFile("<opml/>");
    await submit();
    expect(document.querySelector('[data-slot="import-summary"]')?.textContent).toContain(
      "Imported 0, skipped 0, failed 0.",
    );

    await chooseFile("<opml>");
    await submit();

    expect(document.querySelector('[data-slot="alert"]')?.textContent).toContain(
      "malformed OPML XML",
    );
    expect(document.querySelector('[data-slot="import-summary"]')).toBeNull();
  });
});
