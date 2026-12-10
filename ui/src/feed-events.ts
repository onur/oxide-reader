import type { components } from "./api.generated";

export type Feed = components["schemas"]["Feed"];

/// Dispatched on `window` when a feed is created, so the sidebar can show it
/// in its category without reloading the page.
const FEED_ADDED = "feed-added";

/// Dispatched when a feed's URL changes, so the entry list reloads the feed's
/// replaced entries.
const FEED_UPDATED = "feed-updated";

/// Dispatched when a feed is deleted, so the entry list drops its entries.
const FEED_DELETED = "feed-deleted";

/// Dispatched when a feed is refreshed, so the entry list reloads its entries.
const FEED_REFRESHED = "feed-refreshed";

function announce(eventName: string, feed: Feed) {
  window.dispatchEvent(new CustomEvent<Feed>(eventName, { detail: feed }));
}

function subscribe(eventName: string, listener: (feed: Feed) => void) {
  function handle(event: Event) {
    listener((event as CustomEvent<Feed>).detail);
  }

  window.addEventListener(eventName, handle);
  return () => window.removeEventListener(eventName, handle);
}

export function announceFeedAdded(feed: Feed) {
  announce(FEED_ADDED, feed);
}

export function onFeedAdded(listener: (feed: Feed) => void) {
  return subscribe(FEED_ADDED, listener);
}

export function announceFeedUpdated(feed: Feed) {
  announce(FEED_UPDATED, feed);
}

export function onFeedUpdated(listener: (feed: Feed) => void) {
  return subscribe(FEED_UPDATED, listener);
}

export function announceFeedDeleted(feed: Feed) {
  announce(FEED_DELETED, feed);
}

export function onFeedDeleted(listener: (feed: Feed) => void) {
  return subscribe(FEED_DELETED, listener);
}

export function announceFeedRefreshed(feed: Feed) {
  announce(FEED_REFRESHED, feed);
}

export function onFeedRefreshed(listener: (feed: Feed) => void) {
  return subscribe(FEED_REFRESHED, listener);
}
