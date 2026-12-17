import {
  type ReactNode,
  type SetStateAction,
  useCallback,
  useEffect,
  useRef,
  useState,
} from "react";
import { api } from "./api";
import { onCategoryAdded } from "./category-events";
import { announceFeedRefreshed, type Feed, onFeedAdded } from "./feed-events";
import { type Category, LibraryContext } from "./library";

function errorMessage(error: { error: string } | undefined, fallback: string) {
  return error?.error ?? fallback;
}

/// Loads the feeds and categories and shares a single copy between the sidebar
/// and the entry list. Updates come from explicit actions only.
export function LibraryProvider({ children }: { children: ReactNode }) {
  const [categories, setCategories] = useState<Category[]>([]);
  const [feeds, setFeedsState] = useState<Feed[]>([]);
  const [categoriesLoaded, setCategoriesLoaded] = useState(false);
  const [feedsLoaded, setFeedsLoaded] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const feedsGeneration = useRef(0);

  const setFeeds = useCallback((action: SetStateAction<Feed[]>) => {
    feedsGeneration.current++;
    setFeedsState(action);
  }, []);

  useEffect(() => {
    let cancelled = false;
    const generation = feedsGeneration.current;

    api
      .GET("/api/categories")
      .then(({ data, error }) => {
        if (cancelled) {
          return;
        }
        if (data) {
          setCategories(data);
        } else {
          setError(errorMessage(error, "Could not load categories."));
        }
      })
      .catch(() => {
        if (!cancelled) {
          setError("Could not load categories.");
        }
      })
      .finally(() => {
        if (!cancelled) {
          setCategoriesLoaded(true);
        }
      });

    api
      .GET("/api/feeds")
      .then(({ data, error }) => {
        if (cancelled) {
          return;
        }
        if (data) {
          if (feedsGeneration.current === generation) {
            setFeedsState(data);
          }
        } else {
          setError(errorMessage(error, "Could not load feeds."));
        }
      })
      .catch(() => {
        if (!cancelled) {
          setError("Could not load feeds.");
        }
      })
      .finally(() => {
        if (!cancelled) {
          setFeedsLoaded(true);
        }
      });

    const removeCategoryAddedListener = onCategoryAdded((category) => {
      setCategories((current) => [...current, category]);
    });

    const removeFeedAddedListener = onFeedAdded((feed) => {
      setFeeds((current) => [...current, feed]);
    });

    return () => {
      cancelled = true;
      removeCategoryAddedListener();
      removeFeedAddedListener();
    };
  }, [setFeeds]);

  async function refreshFeed(feed: Feed) {
    setError(null);
    feedsGeneration.current++;
    let failure: string | null = null;

    try {
      const { data, error } = await api.POST("/api/feeds/{id}/refresh", {
        params: { path: { id: feed.id } },
      });

      if (data) {
        setFeeds((current) => current.map((item) => (item.id === data.id ? data : item)));
        announceFeedRefreshed(feed);
        return;
      }
      failure = errorMessage(error, "Could not refresh the feed.");
    } catch {
      failure = "Could not refresh the feed.";
    }

    setError(failure);

    // A failed refresh stores its error on the feed; reload so the warning shows.
    const generation = ++feedsGeneration.current;
    try {
      const { data } = await api.GET("/api/feeds");
      if (data && feedsGeneration.current === generation) {
        setFeedsState(data);
      }
    } catch {
      // The generic alert still reports the failed refresh.
    }
  }

  return (
    <LibraryContext.Provider
      value={{
        categories,
        setCategories,
        feeds,
        setFeeds,
        loaded: categoriesLoaded && feedsLoaded,
        error,
        setError,
        refreshFeed,
      }}
    >
      {children}
    </LibraryContext.Provider>
  );
}
