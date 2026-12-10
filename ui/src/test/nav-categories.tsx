import { vi } from "vitest";
import { NavCategories } from "@/components/nav-categories";
import { SidebarProvider } from "@/components/ui/sidebar";
import { TooltipProvider } from "@/components/ui/tooltip";
import { LibraryProvider } from "@/src/library-provider";
import type { Selection } from "@/src/selection";
import { render } from "./render";

export const categories = [
  { id: 1, name: "News", position: 1 },
  { id: 2, name: "Tech", position: 2 },
  { id: 3, name: "Design", position: 3 },
];

export const feed = {
  id: 10,
  url: "https://example.com/rust.xml",
  title: "Rust Blog",
  category_id: 1,
  position: 1,
};

export const feedA = {
  id: 10,
  url: "https://example.com/a.xml",
  title: "Feed A",
  category_id: 1,
  position: 1,
};

export const feedB = {
  id: 11,
  url: "https://example.com/b.xml",
  title: "Feed B",
  category_id: 1,
  position: 2,
};

export const feedC = {
  id: 12,
  url: "https://example.com/c.xml",
  title: "Feed C",
  category_id: 1,
  position: 3,
};

export const techFeed = {
  id: 11,
  url: "https://example.com/b.xml",
  title: "Feed B",
  category_id: 2,
  position: 1,
};

/// Render `NavCategories` inside the providers it expects.
export async function renderNav(
  selection: Selection = { kind: "all" },
  onSelect: (selection: Selection) => void = vi.fn(),
) {
  const result = await render(
    <TooltipProvider>
      <LibraryProvider>
        <SidebarProvider>
          <NavCategories selection={selection} onSelect={onSelect} />
        </SidebarProvider>
      </LibraryProvider>
    </TooltipProvider>,
  );

  return { ...result, onSelect };
}

/// The first menu items are "All entries" and "Favorites", not categories.
export function categoryItems(container: HTMLElement) {
  return [...container.querySelectorAll<HTMLLIElement>('[data-slot="sidebar-menu-item"]')].slice(2);
}
