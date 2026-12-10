-- The feeds the reader follows and the entries downloaded from them.

-- Feeds can be grouped into categories, which are ordered by a REAL position
-- using fractional indexing: a new position is the midpoint of its neighbours.
CREATE TABLE categories (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    position REAL NOT NULL
) STRICT;

-- Feeds without a category of their own belong to this default category, and it
-- also receives the feeds whose category is deleted. It can never be deleted.
INSERT INTO categories (id, name, position) VALUES (0, 'Uncategorized', 1.0);

CREATE TABLE feeds (
    id INTEGER PRIMARY KEY,
    url TEXT NOT NULL UNIQUE,
    title TEXT,
    site_url TEXT,
    -- Description of the site, as declared by the feed.
    description TEXT,
    category_id INTEGER NOT NULL DEFAULT 0
        REFERENCES categories (id) ON DELETE SET DEFAULT,
    -- Minutes between refreshes; NULL uses the default interval.
    refresh_interval INTEGER,
    -- Overrides the user agent the feed is fetched with; NULL uses the default.
    user_agent TEXT,
    -- Base64 encoded favicon of site_url; NULL until one is fetched.
    favicon TEXT,
    -- MIME type of favicon, for example "image/png"; NULL when there is none.
    favicon_mime_type TEXT,
    -- Order of the feed within its category, using fractional indexing: a new
    -- position is the midpoint of its neighbours.
    position REAL NOT NULL,
    -- When the feed was last fetched, as ISO 8601 (RFC 3339) in UTC.
    refreshed_at TEXT,
    -- Why the last refresh attempt failed; NULL when it succeeded.
    refresh_error_message TEXT,
    -- ISO 8601 (RFC 3339) in UTC.
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
) STRICT;

CREATE INDEX feeds_by_category ON feeds (category_id, position);

CREATE TABLE entries (
    id INTEGER PRIMARY KEY,
    feed_id INTEGER NOT NULL REFERENCES feeds (id) ON DELETE CASCADE,
    guid TEXT NOT NULL,
    url TEXT,
    title TEXT,
    author TEXT,
    content TEXT,
    -- ISO 8601 (RFC 3339) in UTC.
    published_at TEXT,
    -- Sort key for the entry lists: published_at with NULL replaced by ''.
    -- Keeping it non-NULL and indexed lets cursor pagination seek the index.
    sort_key TEXT NOT NULL GENERATED ALWAYS AS (COALESCE(published_at, '')) STORED,
    -- ISO 8601 (RFC 3339) in UTC.
    read_at TEXT,
    -- Whether the user marked the entry as a favorite; 0 or 1.
    favorite INTEGER NOT NULL DEFAULT 0 CHECK (favorite IN (0, 1)),
    -- ISO 8601 (RFC 3339) in UTC.
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    UNIQUE (feed_id, guid)
) STRICT;

CREATE INDEX entries_by_feed ON entries (feed_id, sort_key DESC, id DESC);

-- The main list: every feed's entries newest first. The extra id column keeps
-- entries published at the same time in a stable order without a sort.
CREATE INDEX entries_by_published ON entries (sort_key DESC, id DESC);

CREATE INDEX entries_by_favorite ON entries (sort_key DESC, id DESC) WHERE favorite = 1;
