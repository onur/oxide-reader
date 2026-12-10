import { createContext, type Dispatch, type SetStateAction, useContext } from "react";
import type { components } from "./api.generated";
import type { Feed } from "./feed-events";

export type Category = components["schemas"]["Category"];

/// The feeds and categories the reader has loaded, shared by the sidebar and
/// the entry list so both show the same data without fetching it twice.
export type Library = {
  categories: Category[];
  setCategories: Dispatch<SetStateAction<Category[]>>;
  feeds: Feed[];
  setFeeds: Dispatch<SetStateAction<Feed[]>>;
  loaded: boolean;
  error: string | null;
  setError: Dispatch<SetStateAction<string | null>>;
  /// Refreshes one feed and updates the shared library, including the stored
  /// refresh error when the refresh fails.
  refreshFeed: (feed: Feed) => Promise<void>;
};

export const LibraryContext = createContext<Library | null>(null);

export function useLibrary() {
  const library = useContext(LibraryContext);
  if (!library) {
    throw new Error("useLibrary must be used within a LibraryProvider");
  }
  return library;
}
