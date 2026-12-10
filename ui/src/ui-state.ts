import type { ReadFilter } from "@/components/entries";
import type { Feed } from "./feed-events";
import type { Category } from "./library";
import type { Selection } from "./selection";

const SIDEBAR_OPEN_KEY = "sidebar-open";
const READ_FILTER_KEY = "read-filter";
const SELECTION_KEY = "selection";

function read(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    // localStorage can be unavailable when storage is blocked.
    return null;
  }
}

function write(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {
    // The choice still applies for this session.
  }
}

export function storedSidebarOpen(): boolean {
  return read(SIDEBAR_OPEN_KEY) !== "false";
}

export function storeSidebarOpen(open: boolean) {
  write(SIDEBAR_OPEN_KEY, String(open));
}

function isReadFilter(value: string | null): value is ReadFilter {
  return value === "all" || value === "read" || value === "unread";
}

export function storedReadFilter(): ReadFilter {
  const value = read(READ_FILTER_KEY);
  return isReadFilter(value) ? value : "all";
}

export function storeReadFilter(filter: ReadFilter) {
  write(READ_FILTER_KEY, filter);
}

function isSelection(value: unknown): value is Selection {
  if (typeof value !== "object" || value === null) {
    return false;
  }

  const candidate = value as Record<string, unknown>;
  switch (candidate.kind) {
    case "all":
    case "favorites":
      return true;
    case "category":
      return typeof candidate.id === "number" && typeof candidate.name === "string";
    case "feed":
      return (
        typeof candidate.id === "number" &&
        typeof candidate.title === "string" &&
        typeof candidate.categoryId === "number" &&
        typeof candidate.categoryName === "string"
      );
    default:
      return false;
  }
}

export function storedSelection(): Selection {
  const raw = read(SELECTION_KEY);
  if (raw !== null) {
    try {
      const parsed: unknown = JSON.parse(raw);
      if (isSelection(parsed)) {
        return parsed;
      }
    } catch {
      // Ignore malformed stored state and fall back to the default.
    }
  }
  return { kind: "all" };
}

export function storeSelection(selection: Selection) {
  write(SELECTION_KEY, JSON.stringify(selection));
}

/// Resolves a selection against the loaded library, refreshing its display
/// fields and falling back to all entries when the target is gone.
export function reconcileSelection(
  selection: Selection,
  categories: Category[],
  feeds: Feed[],
): Selection {
  switch (selection.kind) {
    case "category": {
      const category = categories.find((item) => item.id === selection.id);
      return category
        ? { kind: "category", id: category.id, name: category.name }
        : { kind: "all" };
    }
    case "feed": {
      const feed = feeds.find((item) => item.id === selection.id);
      if (!feed) {
        return { kind: "all" };
      }
      const category = categories.find((item) => item.id === feed.category_id);
      return {
        kind: "feed",
        id: feed.id,
        title: feed.title ?? feed.url,
        categoryId: feed.category_id,
        categoryName: category?.name ?? selection.categoryName,
      };
    }
    default:
      return selection;
  }
}

export function sameSelection(a: Selection, b: Selection): boolean {
  switch (a.kind) {
    case "all":
      return b.kind === "all";
    case "favorites":
      return b.kind === "favorites";
    case "category":
      return b.kind === "category" && a.id === b.id && a.name === b.name;
    case "feed":
      return (
        b.kind === "feed" &&
        a.id === b.id &&
        a.title === b.title &&
        a.categoryId === b.categoryId &&
        a.categoryName === b.categoryName
      );
  }
}
