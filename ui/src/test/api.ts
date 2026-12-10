import { vi } from "vitest";
import { api } from "@/src/api";

type MockGetsOptions = {
  categories?: unknown[];
  feeds?: unknown[];
  entries?: unknown[];
};

/// Route `api.GET` calls for categories, feeds, and entries to fixture data.
export function mockGets({ categories = [], feeds = [], entries = [] }: MockGetsOptions = {}) {
  vi.mocked(api.GET).mockImplementation((async (path: string) => {
    if (path === "/api/categories") {
      return { data: categories };
    }
    if (path === "/api/feeds") {
      return { data: feeds };
    }
    if (path === "/api/entries") {
      return { data: { entries, next_cursor: null } };
    }
    return { data: undefined };
  }) as never);
}
