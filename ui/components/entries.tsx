// biome-ignore-all lint/security/noDangerouslySetInnerHtml: the API sanitizes entry content before storing it
"use client";

import { ExternalLinkIcon, InboxIcon, RssIcon, StarIcon, TriangleAlertIcon } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { Alert, AlertAction, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Empty, EmptyHeader, EmptyMedia, EmptyTitle } from "@/components/ui/empty";
import { Skeleton } from "@/components/ui/skeleton";
import { cn } from "@/lib/utils";
import { api } from "@/src/api";
import type { components } from "@/src/api.generated";
import type { Feed } from "@/src/feed-events";
import type { Category } from "@/src/library";
import { relativeTime } from "@/src/relative-time";
import type { Selection } from "@/src/selection";

type Entry = components["schemas"]["Entry"];

/// Which entries to show by read state. `"all"` does not filter.
export type ReadFilter = "all" | "read" | "unread";

/// The feed an entry came from: its favicon when it has one, and its title.
function Source({ feed }: { feed: Feed | undefined }) {
  return (
    <span className="flex min-w-0 items-center gap-2 text-sm text-muted-foreground">
      {feed?.favicon && feed.favicon_mime_type ? (
        <img
          src={`data:${feed.favicon_mime_type};base64,${feed.favicon}`}
          alt=""
          className="size-4 shrink-0 rounded-sm"
        />
      ) : (
        <RssIcon className="size-4 shrink-0" />
      )}
      <span className="hidden truncate md:inline">{feed?.title ?? feed?.url ?? ""}</span>
    </span>
  );
}

export function Entries({
  selection,
  onSelect,
  feeds,
  categories,
  readFilter,
  onRefreshFeed,
}: {
  selection: Selection;
  onSelect: (selection: Selection) => void;
  feeds: Feed[];
  categories: Category[];
  readFilter: ReadFilter;
  onRefreshFeed: (feed: Feed) => Promise<void>;
}) {
  const [entries, setEntries] = useState<Entry[]>([]);
  const [nextCursor, setNextCursor] = useState<string | null>(null);
  const [expandedId, setExpandedId] = useState<number | null>(null);
  const [loading, setLoading] = useState(true);
  const [loadingMore, setLoadingMore] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [moreError, setMoreError] = useState<string | null>(null);
  const [favoriteError, setFavoriteError] = useState<string | null>(null);
  const [now, setNow] = useState(() => Date.now());
  const itemRefs = useRef(new Map<number, HTMLLIElement>());
  const sentinelRef = useRef<HTMLDivElement>(null);
  const generationRef = useRef(0);
  const loadingMoreRef = useRef(false);
  const togglingRef = useRef(new Set<number>());
  const markingReadRef = useRef(new Set<number>());

  const feedId = selection.kind === "feed" ? selection.id : undefined;
  const categoryId = selection.kind === "category" ? selection.id : undefined;
  const favorite = selection.kind === "favorites" ? true : undefined;
  const read = readFilter === "all" ? undefined : readFilter === "read";
  const feedsById = new Map(feeds.map((feed) => [feed.id, feed]));
  const categoryNames = new Map(categories.map((category) => [category.id, category.name]));

  useEffect(() => {
    const generation = ++generationRef.current;
    setEntries([]);
    setNextCursor(null);
    setLoading(true);
    setLoadingMore(false);
    setError(null);
    setMoreError(null);
    setFavoriteError(null);
    loadingMoreRef.current = false;

    api
      .GET("/api/entries", {
        params: {
          query: {
            feed_id: feedId,
            category_id: categoryId,
            favorite,
            read,
            cursor: undefined,
          },
        },
      })
      .then(({ data, error }) => {
        if (generationRef.current !== generation) {
          return;
        }
        setLoading(false);
        if (data) {
          setEntries(data.entries);
          setNextCursor(data.next_cursor ?? null);
        } else {
          setError(error?.error ?? "Could not load entries.");
        }
      })
      .catch(() => {
        if (generationRef.current !== generation) {
          return;
        }
        setLoading(false);
        setError("Could not load entries.");
      });

    return () => {
      if (generationRef.current === generation) {
        generationRef.current++;
      }
    };
  }, [feedId, categoryId, favorite, read]);

  const loadMore = useCallback(() => {
    if (loadingMoreRef.current || nextCursor === null) {
      return;
    }
    const generation = generationRef.current;
    loadingMoreRef.current = true;
    setLoadingMore(true);
    setMoreError(null);

    api
      .GET("/api/entries", {
        params: {
          query: {
            feed_id: feedId,
            category_id: categoryId,
            favorite,
            read,
            cursor: nextCursor,
          },
        },
      })
      .then(({ data, error }) => {
        if (generationRef.current !== generation) {
          return;
        }
        if (data) {
          setEntries((current) => [...current, ...data.entries]);
          setNextCursor(data.next_cursor ?? null);
        } else {
          setMoreError(error?.error ?? "Could not load more entries.");
        }
      })
      .catch(() => {
        if (generationRef.current === generation) {
          setMoreError("Could not load more entries.");
        }
      })
      .finally(() => {
        if (generationRef.current === generation) {
          loadingMoreRef.current = false;
          setLoadingMore(false);
        }
      });
  }, [feedId, categoryId, favorite, read, nextCursor]);

  async function toggleFavorite(entry: Entry) {
    if (togglingRef.current.has(entry.id)) {
      return;
    }
    togglingRef.current.add(entry.id);
    setFavoriteError(null);
    try {
      const { data, error } = await api.PATCH("/api/entries/{id}", {
        params: { path: { id: entry.id } },
        body: { favorite: !entry.favorite },
      });
      if (data) {
        setEntries((current) =>
          selection.kind === "favorites" && !data.favorite
            ? current.filter((item) => item.id !== data.id)
            : current.map((item) => (item.id === data.id ? data : item)),
        );
      } else {
        setFavoriteError(error?.error ?? "Could not update the favorite.");
      }
    } catch {
      setFavoriteError("Could not update the favorite.");
    } finally {
      togglingRef.current.delete(entry.id);
    }
  }

  async function markRead(entry: Entry) {
    if (entry.read_at || markingReadRef.current.has(entry.id)) {
      return;
    }
    markingReadRef.current.add(entry.id);
    try {
      const { data } = await api.PATCH("/api/entries/{id}", {
        params: { path: { id: entry.id } },
        body: { read: true },
      });
      if (data) {
        setEntries((current) =>
          current.map((item) =>
            item.id === data.id ? { ...item, read_at: data.read_at ?? null } : item,
          ),
        );
      }
    } catch {
      // Opening an entry should still work when its read state cannot be saved.
    } finally {
      markingReadRef.current.delete(entry.id);
    }
  }

  useEffect(() => {
    if (nextCursor === null) {
      return;
    }
    const sentinel = sentinelRef.current;
    if (!sentinel || typeof IntersectionObserver === "undefined") {
      return;
    }
    const observer = new IntersectionObserver(
      (visible) => {
        if (visible.some((item) => item.isIntersecting)) {
          loadMore();
        }
      },
      { rootMargin: "200px" },
    );
    observer.observe(sentinel);
    return () => observer.disconnect();
  }, [nextCursor, loadMore]);

  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 60_000);
    return () => clearInterval(timer);
  }, []);

  useEffect(() => {
    if (expandedId !== null) {
      itemRefs.current.get(expandedId)?.scrollIntoView?.({ block: "start", behavior: "instant" });
    }
  }, [expandedId]);

  const selectedFeed = selection.kind === "feed" ? feedsById.get(selection.id) : undefined;
  const refreshBanner = selectedFeed?.refresh_error_message ? (
    <Alert variant="destructive" className="mx-4 mt-4">
      <TriangleAlertIcon />
      <AlertTitle>Last refresh failed</AlertTitle>
      <AlertDescription>{selectedFeed.refresh_error_message}</AlertDescription>
      <AlertAction>
        <Button
          type="button"
          size="sm"
          variant="outline"
          onClick={() => void onRefreshFeed(selectedFeed)}
        >
          Retry
        </Button>
      </AlertAction>
    </Alert>
  ) : null;

  if (loading) {
    return (
      <>
        {refreshBanner}
        <div role="status" aria-label="Loading entries" className="flex flex-col gap-4 p-4">
          {[0, 1, 2].map((row) => (
            <div key={row} className="flex items-center gap-4">
              <Skeleton className="size-4 rounded-sm" />
              <Skeleton className="h-4 w-40" />
              <Skeleton className="h-4 flex-1" />
              <Skeleton className="h-3 w-16" />
            </div>
          ))}
        </div>
      </>
    );
  }

  if (error) {
    return (
      <>
        {refreshBanner}
        <div className="p-4">
          <Alert variant="destructive">
            <AlertDescription>{error}</AlertDescription>
          </Alert>
        </div>
      </>
    );
  }

  if (entries.length === 0) {
    return (
      <>
        {refreshBanner}
        <Empty>
          <EmptyHeader>
            <EmptyMedia variant="icon">
              <InboxIcon />
            </EmptyMedia>
            <EmptyTitle>
              {selection.kind === "favorites"
                ? "No favorite entries yet."
                : readFilter === "read"
                  ? "No read entries yet."
                  : readFilter === "unread"
                    ? "No unread entries yet."
                    : "No entries yet."}
            </EmptyTitle>
          </EmptyHeader>
        </Empty>
      </>
    );
  }

  return (
    <>
      {refreshBanner}
      {favoriteError ? (
        <Alert variant="destructive" className="mx-4 mt-4">
          <AlertDescription>{favoriteError}</AlertDescription>
        </Alert>
      ) : null}
      <ul>
        {entries.map((entry) => {
          const expanded = entry.id === expandedId;
          const publishedAt = entry.published_at;
          const feed = feedsById.get(entry.feed_id);

          return (
            <li
              key={entry.id}
              ref={(element) => {
                if (element) {
                  itemRefs.current.set(entry.id, element);
                }
                return () => {
                  itemRefs.current.delete(entry.id);
                };
              }}
              className="border-b last:border-b-0"
            >
              <div
                className={cn(
                  "flex w-full items-stretch px-4 transition-colors hover:bg-accent",
                  expanded && "bg-accent",
                )}
              >
                <button
                  type="button"
                  aria-label={entry.favorite ? "Remove from favorites" : "Add to favorites"}
                  aria-pressed={entry.favorite}
                  className="flex shrink-0 cursor-pointer items-center pr-3 text-muted-foreground hover:text-foreground"
                  onClick={() => void toggleFavorite(entry)}
                >
                  <StarIcon
                    className={cn("size-4", entry.favorite && "fill-current text-primary")}
                  />
                </button>
                <button
                  type="button"
                  aria-label={`Show entries from ${feed?.title ?? feed?.url ?? "feed"}`}
                  className="flex w-8 shrink-0 cursor-pointer items-center py-3 pr-4 text-left md:w-50"
                  onClick={() => {
                    if (!feed) {
                      return;
                    }
                    onSelect({
                      kind: "feed",
                      id: feed.id,
                      title: feed.title ?? feed.url,
                      categoryId: feed.category_id,
                      categoryName: categoryNames.get(feed.category_id) ?? "",
                    });
                  }}
                >
                  <Source feed={feed} />
                </button>
                {entry.url ? (
                  <a
                    href={entry.url}
                    target="_blank"
                    rel="noreferrer"
                    aria-label={`Open ${entry.title ?? entry.url} in a new window`}
                    className="hidden shrink-0 items-center pr-3 text-muted-foreground hover:text-foreground md:flex"
                  >
                    <ExternalLinkIcon className="size-4" />
                  </a>
                ) : (
                  <span aria-hidden="true" className="mr-3 hidden size-4 shrink-0 md:block" />
                )}
                <button
                  type="button"
                  aria-expanded={expanded}
                  className="flex min-w-0 flex-1 cursor-pointer items-center gap-4 py-3 text-left"
                  onClick={() => {
                    if (expanded) {
                      setExpandedId(null);
                    } else {
                      setExpandedId(entry.id);
                      void markRead(entry);
                    }
                  }}
                >
                  <span
                    className={cn(
                      "min-w-0 flex-1 truncate text-sm",
                      entry.read_at ? "font-normal" : "font-bold",
                    )}
                  >
                    {entry.title ?? entry.url ?? "(untitled)"}
                  </span>
                  {publishedAt ? (
                    <time
                      dateTime={publishedAt}
                      className="hidden shrink-0 text-xs text-muted-foreground md:inline"
                    >
                      {relativeTime(publishedAt, now)}
                    </time>
                  ) : null}
                </button>
              </div>
              {expanded ? (
                <article className="border-t px-4 py-6">
                  <div className="mx-auto max-w-[650px]">
                    <h2 className="text-2xl font-semibold">{entry.title ?? "(untitled)"}</h2>
                    <p className="mt-2 flex flex-wrap items-center gap-x-2 gap-y-1 text-sm text-muted-foreground">
                      <Source feed={feed} />
                      {entry.author ? <span>By: {entry.author}</span> : null}
                      {publishedAt ? (
                        <time dateTime={publishedAt}>{relativeTime(publishedAt, now)}</time>
                      ) : null}
                    </p>
                    {entry.url ? (
                      <a
                        href={entry.url}
                        target="_blank"
                        rel="noreferrer"
                        className="mt-4 block break-all text-sm text-primary underline"
                      >
                        {entry.url}
                      </a>
                    ) : null}
                    {entry.content ? (
                      <div
                        className="mt-4 text-sm leading-relaxed [&_a]:text-primary [&_a]:underline [&_h1]:mt-6 [&_h1]:text-2xl [&_h1]:font-semibold [&_h2]:mt-6 [&_h2]:text-xl [&_h2]:font-semibold [&_h3]:mt-5 [&_h3]:text-lg [&_h3]:font-semibold [&_h4]:mt-4 [&_h4]:text-base [&_h4]:font-semibold [&_h5]:mt-4 [&_h5]:text-sm [&_h5]:font-semibold [&_h6]:mt-4 [&_h6]:text-sm [&_h6]:font-semibold [&_h6]:text-muted-foreground [&_img]:max-w-full [&_li]:mt-1 [&_ol]:mt-3 [&_ol]:list-decimal [&_ol]:pl-6 [&_p]:mt-3 [&_ul]:mt-3 [&_ul]:list-disc [&_ul]:pl-6"
                        dangerouslySetInnerHTML={{ __html: entry.content }}
                        ref={(el) => {
                          // Sanitized feed HTML cannot carry attributes we trust, so force links out.
                          el?.querySelectorAll("a").forEach((link) => {
                            link.target = "_blank";
                            link.rel = "noopener noreferrer";
                          });
                        }}
                      />
                    ) : (
                      <p className="mt-4 text-sm text-muted-foreground">
                        This entry has no content.
                      </p>
                    )}
                  </div>
                </article>
              ) : null}
            </li>
          );
        })}
      </ul>
      {nextCursor !== null ? (
        <div ref={sentinelRef} className="flex justify-center p-4">
          {loadingMore ? (
            <div role="status" aria-label="Loading more entries">
              <Skeleton className="h-4 w-32" />
            </div>
          ) : null}
          {moreError ? (
            <Alert variant="destructive" className="w-fit">
              <AlertDescription className="flex items-center gap-2">
                {moreError}
                <Button type="button" variant="link" size="sm" onClick={loadMore}>
                  Retry
                </Button>
              </AlertDescription>
            </Alert>
          ) : null}
        </div>
      ) : null}
    </>
  );
}
