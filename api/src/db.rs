//! SQLite access and schema migrations.
//!
//! The API talks to one SQLite database through [`Db`]. Opening it creates the
//! file if it does not exist and applies the migrations embedded from
//! `api/migrations` at compile time.

use std::{str::FromStr, time::Duration};

#[cfg(test)]
use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use sqlx::{
    QueryBuilder, Sqlite, SqlitePool, Transaction,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
};

use crate::{
    categories::{Category, UNCATEGORIZED_ID},
    dates,
    entries::{Entry, EntryCursor},
    error::{Error, Result},
    feed_fetch::{EntryDetails, FeedDetails},
    feeds::{Feed, UpdateFeed, feed_url, validate_refresh_interval},
};

/// The database used when `DATABASE_URL` is not set.
pub(crate) const DEFAULT_DATABASE_URL: &str = "sqlite://oxide-reader.db";

/// A handle to the application's SQLite database.
pub(crate) struct Db {
    pool: SqlitePool,
}

/// The parts of a feed the refresher needs to fetch it again.
#[derive(Debug, sqlx::FromRow)]
pub(crate) struct RefreshFeed {
    pub id: i64,
    pub url: String,
    pub user_agent: Option<String>,
}

impl Db {
    /// Opens `database_url`, creating the database if necessary, and brings the
    /// schema up to date.
    pub(crate) async fn connect(database_url: &str) -> Result<Self> {
        let options = SqliteConnectOptions::from_str(database_url)?
            .create_if_missing(true)
            .foreign_keys(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .busy_timeout(Duration::from_secs(5));

        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .connect_with(options)
            .await?;

        sqlx::migrate!("./migrations").run(&pool).await?;
        Ok(Self { pool })
    }

    /// Runs a trivial query, proving the database answers.
    pub(crate) async fn ping(&self) -> Result<()> {
        sqlx::query("SELECT 1").execute(&self.pool).await?;
        Ok(())
    }

    /// Every category, in the order they are shown.
    pub(crate) async fn list_categories(&self) -> Result<Vec<Category>> {
        let categories = sqlx::query_as(
            "SELECT id, name, position FROM categories ORDER BY position ASC, id ASC",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(categories)
    }

    /// Inserts a category at the bottom of the list.
    pub(crate) async fn create_category(&self, name: &str) -> Result<Category> {
        let name = category_name(name)?;
        let category = sqlx::query_as(
            "INSERT INTO categories (name, position)
             SELECT ?, COALESCE(MAX(position), 0.0) + 1.0 FROM categories
             RETURNING id, name, position",
        )
        .bind(name)
        .fetch_one(&self.pool)
        .await
        .map_err(category_conflict)?;
        Ok(category)
    }

    /// Renames a category, moves it to `index`, or both.
    ///
    /// `index` is the zero-based index the category should occupy in the list
    /// with itself removed, so moving it down lands it after the category it
    /// passed; indexes past the end append. The stored position is derived from
    /// the neighbours at that index.
    pub(crate) async fn update_category(
        &self,
        id: i64,
        name: Option<&str>,
        index: Option<i64>,
    ) -> Result<Category> {
        let name = name.map(category_name).transpose()?;
        // An immediate transaction serialises writers before the neighbours are
        // read, so two moves cannot pick positions that collide.
        let mut transaction = self.pool.begin_with("BEGIN IMMEDIATE").await?;

        let mut order: Vec<(i64, f64)> =
            sqlx::query_as("SELECT id, position FROM categories ORDER BY position ASC, id ASC")
                .fetch_all(&mut *transaction)
                .await?;
        if !order.iter().any(|(existing, _)| *existing == id) {
            return Err(Error::NotFound("category not found"));
        }

        let position = match index {
            Some(index) => Some(move_category(id, index, &mut order, &mut transaction).await?),
            None => None,
        };

        let category = sqlx::query_as(
            "UPDATE categories SET name = COALESCE(?, name), position = COALESCE(?, position)
             WHERE id = ? RETURNING id, name, position",
        )
        .bind(name)
        .bind(position)
        .bind(id)
        .fetch_one(&mut *transaction)
        .await
        .map_err(category_conflict)?;
        transaction.commit().await?;
        Ok(category)
    }

    /// Deletes a category, moving its feeds to the Uncategorized category. The
    /// Uncategorized category itself can never be deleted.
    pub(crate) async fn delete_category(&self, id: i64) -> Result<()> {
        if id == UNCATEGORIZED_ID {
            return Err(Error::Conflict(
                "the Uncategorized category cannot be deleted",
            ));
        }
        let deleted = sqlx::query("DELETE FROM categories WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?
            .rows_affected();
        if deleted == 0 {
            return Err(Error::NotFound("category not found"));
        }
        Ok(())
    }

    /// Rejects the URL and category a new feed would be rejected on, before its
    /// URL is fetched.
    pub(crate) async fn check_new_feed(&self, url: &str, category_id: i64) -> Result<()> {
        let (url_exists, category_exists): (bool, bool) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM feeds WHERE url = ?),
                    EXISTS (SELECT 1 FROM categories WHERE id = ?)",
        )
        .bind(url)
        .bind(category_id)
        .fetch_one(&self.pool)
        .await?;

        if url_exists {
            return Err(Error::Conflict("a feed with that URL already exists"));
        }
        if !category_exists {
            return Err(Error::BadRequest("category not found"));
        }
        Ok(())
    }

    /// The feed with `id`.
    pub(crate) async fn get_feed(&self, id: i64) -> Result<Feed> {
        let feed = sqlx::query_as(
            "SELECT id, url, title, site_url, description, category_id, refresh_interval,
                    user_agent, favicon, favicon_mime_type, position, refresh_error_message
             FROM feeds WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(Error::NotFound("feed not found"))?;
        Ok(feed)
    }

    /// The feed with `id` as the refresher fetches it.
    pub(crate) async fn refresh_feed(&self, id: i64) -> Result<RefreshFeed> {
        let feed = sqlx::query_as("SELECT id, url, user_agent FROM feeds WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or(Error::NotFound("feed not found"))?;
        Ok(feed)
    }

    /// The URL of every feed currently followed.
    pub(crate) async fn feed_urls(&self) -> Result<Vec<String>> {
        let urls = sqlx::query_scalar("SELECT url FROM feeds")
            .fetch_all(&self.pool)
            .await?;
        Ok(urls)
    }

    /// Every feed, grouped by category and ordered as it is shown within it.
    pub(crate) async fn list_feeds(&self) -> Result<Vec<Feed>> {
        let feeds = sqlx::query_as(
            "SELECT id, url, title, site_url, description, category_id, refresh_interval,
                    user_agent, favicon, favicon_mime_type, position, refresh_error_message
             FROM feeds ORDER BY category_id ASC, position ASC, id ASC",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(feeds)
    }

    /// Inserts a feed at the bottom of its category with the details and
    /// entries read from it; its optional settings keep their NULL defaults.
    /// `url` is expected to already be validated and trimmed by the caller.
    pub(crate) async fn create_feed(
        &self,
        url: &str,
        category_id: i64,
        details: &FeedDetails,
    ) -> Result<Feed> {
        let mut transaction = self.pool.begin().await?;
        let feed: Feed = sqlx::query_as(
            "WITH selected (category_id) AS (SELECT ?)
             INSERT INTO feeds (url, title, site_url, description, category_id, favicon,
                                favicon_mime_type, position, refreshed_at)
             SELECT ?, ?, ?, ?, category_id, ?, ?,
                    COALESCE((SELECT MAX(position) FROM feeds
                              WHERE category_id = selected.category_id), 0.0) + 1.0,
                    ?
             FROM selected
             RETURNING id, url, title, site_url, description, category_id, refresh_interval,
                       user_agent, favicon, favicon_mime_type, position,
                       refresh_error_message",
        )
        .bind(category_id)
        .bind(url)
        .bind(details.title.as_deref())
        .bind(details.site_url.as_deref())
        .bind(details.description.as_deref())
        .bind(details.favicon.as_deref())
        .bind(details.favicon_mime_type.as_deref())
        .bind(dates::now())
        .fetch_one(&mut *transaction)
        .await
        .map_err(feed_error)?;
        insert_entries(&mut transaction, feed.id, &details.entries).await?;
        transaction.commit().await?;
        Ok(feed)
    }

    /// Checks that a feed can be updated to `url` and `category_id`, returning
    /// the URL and user agent it is currently fetched with. Rejecting here
    /// avoids fetching a URL that would fail validation anyway.
    pub(crate) async fn check_feed_update(
        &self,
        id: i64,
        url: &str,
        category_id: Option<i64>,
    ) -> Result<RefreshFeed> {
        let current: Option<(String, Option<String>)> =
            sqlx::query_as("SELECT url, user_agent FROM feeds WHERE id = ?")
                .bind(id)
                .fetch_optional(&self.pool)
                .await?;
        let (current_url, user_agent) = current.ok_or(Error::NotFound("feed not found"))?;

        let (url_exists, category_exists): (bool, bool) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM feeds WHERE url = ? AND id != ?),
                    EXISTS (SELECT 1 FROM categories WHERE id = COALESCE(?, 0))",
        )
        .bind(url)
        .bind(id)
        .bind(category_id)
        .fetch_one(&self.pool)
        .await?;

        if url_exists {
            return Err(Error::Conflict("a feed with that URL already exists"));
        }
        if !category_exists {
            return Err(Error::BadRequest("category not found"));
        }

        Ok(RefreshFeed {
            id,
            url: current_url,
            user_agent,
        })
    }

    /// Edits a feed's fields, moving it to `index` within its category when
    /// given. Changing category without an index appends it to the new one.
    /// When the URL changes, `fetched` holds the newly fetched feed details and
    /// entries that replace the old ones unless a field was set explicitly.
    pub(crate) async fn update_feed(
        &self,
        id: i64,
        update: &UpdateFeed,
        fetched: Option<&FeedDetails>,
    ) -> Result<Feed> {
        let url = update.url.as_deref().map(feed_url).transpose()?;
        validate_refresh_interval(update.refresh_interval)?;
        // An immediate transaction serialises writers before the neighbours are
        // read, so two moves cannot pick positions that collide.
        let mut transaction = self.pool.begin_with("BEGIN IMMEDIATE").await?;

        let mut feed: Feed = sqlx::query_as(
            "SELECT id, url, title, site_url, description, category_id, refresh_interval,
                    user_agent, favicon, favicon_mime_type, position, refresh_error_message
             FROM feeds WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&mut *transaction)
        .await?
        .ok_or(Error::NotFound("feed not found"))?;
        let previous_category = feed.category_id;
        let previous_url = feed.url.clone();

        if let Some(details) = fetched {
            if update.title.is_none() {
                feed.title = details.title.clone();
            }
            if update.site_url.is_none() {
                feed.site_url = details.site_url.clone();
            }
            if update.description.is_none() {
                feed.description = details.description.clone();
            }
            if update.favicon.is_none() {
                feed.favicon = details.favicon.clone();
            }
            if update.favicon_mime_type.is_none() {
                feed.favicon_mime_type = details.favicon_mime_type.clone();
            }
        }

        if let Some(url) = url {
            feed.url = url.to_owned();
        }
        if let Some(title) = update.title.clone() {
            feed.title = title;
        }
        if let Some(site_url) = update.site_url.clone() {
            feed.site_url = site_url;
        }
        if let Some(description) = update.description.clone() {
            feed.description = description;
        }
        if let Some(category_id) = update.category_id {
            feed.category_id = category_id;
        }
        if let Some(refresh_interval) = update.refresh_interval {
            feed.refresh_interval = refresh_interval;
        }
        if let Some(user_agent) = update.user_agent.clone() {
            feed.user_agent = user_agent;
        }
        if let Some(favicon) = update.favicon.clone() {
            feed.favicon = favicon;
        }
        if let Some(favicon_mime_type) = update.favicon_mime_type.clone() {
            feed.favicon_mime_type = favicon_mime_type;
        }

        if let Some(index) = update.index {
            feed.position = move_feed(feed.id, feed.category_id, index, &mut transaction).await?;
        } else if feed.category_id != previous_category {
            feed.position = append_feed_position(feed.category_id, &mut transaction).await?;
        }

        let url_changed = feed.url != previous_url;
        let refreshed_at = if url_changed {
            fetched.map(|_| dates::now())
        } else {
            None
        };
        let feed = sqlx::query_as(
            "UPDATE feeds
             SET url = ?, title = ?, site_url = ?, description = ?, category_id = ?,
                 refresh_interval = ?, user_agent = ?, favicon = ?, favicon_mime_type = ?,
                 position = ?,
                 refreshed_at = CASE WHEN ? THEN ? ELSE refreshed_at END,
                 refresh_error_message =
                     CASE WHEN ? THEN NULL ELSE refresh_error_message END
             WHERE id = ?
             RETURNING id, url, title, site_url, description, category_id, refresh_interval,
                       user_agent, favicon, favicon_mime_type, position,
                       refresh_error_message",
        )
        .bind(&feed.url)
        .bind(feed.title.as_deref())
        .bind(feed.site_url.as_deref())
        .bind(feed.description.as_deref())
        .bind(feed.category_id)
        .bind(feed.refresh_interval)
        .bind(feed.user_agent.as_deref())
        .bind(feed.favicon.as_deref())
        .bind(feed.favicon_mime_type.as_deref())
        .bind(feed.position)
        .bind(url_changed)
        .bind(refreshed_at.as_deref())
        .bind(url_changed)
        .bind(id)
        .fetch_one(&mut *transaction)
        .await
        .map_err(feed_error)?;

        if let Some(details) = fetched {
            sqlx::query("DELETE FROM entries WHERE feed_id = ?")
                .bind(id)
                .execute(&mut *transaction)
                .await?;
            insert_entries(&mut transaction, id, &details.entries).await?;
        }

        transaction.commit().await?;
        Ok(feed)
    }

    /// Deletes a feed, which removes its entries through the schema.
    pub(crate) async fn delete_feed(&self, id: i64) -> Result<()> {
        let deleted = sqlx::query("DELETE FROM feeds WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?
            .rows_affected();
        if deleted == 0 {
            return Err(Error::NotFound("feed not found"));
        }
        Ok(())
    }

    /// Feeds whose refresh interval has elapsed since they were last fetched.
    /// `refresh_interval` is in minutes; NULL uses the one hour default.
    pub(crate) async fn due_feeds(&self) -> Result<Vec<RefreshFeed>> {
        let feeds = sqlx::query_as(
            "SELECT id, url, user_agent FROM feeds
             WHERE refreshed_at IS NULL
                OR datetime(refreshed_at) <= datetime(
                       'now',
                       '-' || MAX(COALESCE(refresh_interval, 60), 0) || ' minutes'
                   )
             ORDER BY refreshed_at ASC, id ASC",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(feeds)
    }

    /// Records that a refresh was attempted, whether or not it succeeded, so a
    /// broken feed waits a full interval instead of being retried on every
    /// check. `refresh_error_message` explains a failed attempt and is cleared
    /// by a successful one.
    pub(crate) async fn mark_feed_refreshed(
        &self,
        id: i64,
        refresh_error_message: Option<&str>,
    ) -> Result<()> {
        sqlx::query(
            "UPDATE feeds
             SET refreshed_at = ?, refresh_error_message = ?
             WHERE id = ?",
        )
        .bind(dates::now())
        .bind(refresh_error_message)
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Stores the entries of a refresh, adding new ones and updating the fields
    /// of entries already stored. Read state is left untouched.
    pub(crate) async fn save_entries(&self, feed_id: i64, entries: &[EntryDetails]) -> Result<()> {
        let mut transaction = self.pool.begin().await?;
        insert_entries(&mut transaction, feed_id, entries).await?;
        transaction.commit().await?;
        Ok(())
    }

    /// Entries newest first, optionally limited to one feed, one category,
    /// favorites, or read state, and starting after `cursor`.
    pub(crate) async fn list_entries(
        &self,
        feed_id: Option<i64>,
        category_id: Option<i64>,
        favorite: Option<bool>,
        read: Option<bool>,
        cursor: Option<&EntryCursor>,
        limit: i64,
    ) -> Result<Vec<Entry>> {
        let mut query = QueryBuilder::new(
            "SELECT e.id, e.feed_id, e.title, e.url, e.author, e.content, e.published_at,
                    e.read_at, e.favorite
             FROM entries e",
        );
        if category_id.is_some() {
            query.push(" JOIN feeds f ON f.id = e.feed_id");
        }
        query.push(" WHERE 1 = 1");
        if let Some(feed_id) = feed_id {
            query.push(" AND e.feed_id = ").push_bind(feed_id);
        }
        if let Some(category_id) = category_id {
            query.push(" AND f.category_id = ").push_bind(category_id);
        }
        match favorite {
            // Literal constants instead of bound parameters let SQLite prove
            // the partial `entries_by_favorite` index applies.
            Some(true) => {
                query.push(" AND e.favorite = 1");
            }
            Some(false) => {
                query.push(" AND e.favorite = 0");
            }
            None => {}
        }
        match read {
            Some(true) => {
                query.push(" AND e.read_at IS NOT NULL");
            }
            Some(false) => {
                query.push(" AND e.read_at IS NULL");
            }
            None => {}
        }
        if let Some(cursor) = cursor {
            query
                .push(" AND (e.sort_key, e.id) < (")
                .push_bind(cursor.sort_key.clone())
                .push(", ")
                .push_bind(cursor.id)
                .push(")");
        }
        query
            .push(" ORDER BY e.sort_key DESC, e.id DESC LIMIT ")
            .push_bind(limit);
        let entries: Vec<Entry> = query.build_query_as().fetch_all(&self.pool).await?;
        Ok(entries)
    }

    /// Updates an entry's favorite mark and read state, returning the entry.
    /// Fields left as `None` keep their current value.
    pub(crate) async fn update_entry(
        &self,
        id: i64,
        favorite: Option<bool>,
        read: Option<bool>,
    ) -> Result<Entry> {
        let entry: Entry = sqlx::query_as(
            "UPDATE entries
             SET favorite = COALESCE(?, favorite),
                 read_at = CASE WHEN ? IS NULL THEN read_at WHEN ? THEN ? ELSE NULL END
             WHERE id = ?
             RETURNING id, feed_id, title, url, author, content, published_at, read_at, favorite",
        )
        .bind(favorite)
        .bind(read)
        .bind(read)
        .bind(dates::now())
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(Error::NotFound("entry not found"))?;
        Ok(entry)
    }

    /// When the feed was last refreshed, for tests.
    #[cfg(test)]
    pub(crate) async fn refreshed_at(&self, id: i64) -> Result<Option<String>> {
        let refreshed_at = sqlx::query_scalar("SELECT refreshed_at FROM feeds WHERE id = ?")
            .bind(id)
            .fetch_one(&self.pool)
            .await?;
        Ok(refreshed_at)
    }

    /// The entries stored for a feed, oldest first, as read back by the tests.
    #[cfg(test)]
    pub(crate) async fn stored_entries(&self, feed_id: i64) -> Result<Vec<StoredEntry>> {
        let entries = sqlx::query_as(
            "SELECT guid, url, title, author, content, published_at
             FROM entries WHERE feed_id = ? ORDER BY published_at ASC, id ASC",
        )
        .bind(feed_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(entries)
    }
}

/// A stored entry, as read back by the tests.
#[cfg(test)]
#[derive(Debug, sqlx::FromRow)]
pub(crate) struct StoredEntry {
    pub guid: String,
    pub url: Option<String>,
    pub title: Option<String>,
    pub author: Option<String>,
    pub content: Option<String>,
    pub published_at: Option<String>,
}

/// Inserts `entries`, updating the fields of entries already stored for the
/// feed. The `(feed_id, guid)` pair identifies an entry.
async fn insert_entries(
    transaction: &mut Transaction<'_, Sqlite>,
    feed_id: i64,
    entries: &[EntryDetails],
) -> Result<()> {
    for entry in entries {
        sqlx::query(
            "INSERT INTO entries (feed_id, guid, url, title, author, content, published_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (feed_id, guid) DO UPDATE SET
                 url = excluded.url,
                 title = excluded.title,
                 author = excluded.author,
                 content = excluded.content,
                 published_at = excluded.published_at",
        )
        .bind(feed_id)
        .bind(&entry.guid)
        .bind(entry.url.as_deref())
        .bind(entry.title.as_deref())
        .bind(entry.author.as_deref())
        .bind(entry.content.as_deref())
        .bind(entry.published_at.as_deref())
        .execute(&mut **transaction)
        .await?;
    }
    Ok(())
}

/// Reports a duplicate URL as a conflict and a missing category as a bad request.
fn feed_error(error: sqlx::Error) -> Error {
    match &error {
        sqlx::Error::Database(database) if database.is_unique_violation() => {
            Error::Conflict("a feed with that URL already exists")
        }
        sqlx::Error::Database(database) if database.is_foreign_key_violation() => {
            Error::BadRequest("category not found")
        }
        _ => Error::Database(error),
    }
}

/// Rejects a category name that is empty after trimming.
fn category_name(name: &str) -> Result<&str> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::BadRequest("category name must not be empty"));
    }
    Ok(name)
}

/// Reports a duplicate name as a conflict; other database failures pass through.
fn category_conflict(error: sqlx::Error) -> Error {
    match &error {
        sqlx::Error::Database(database) if database.is_unique_violation() => {
            Error::Conflict("a category with that name already exists")
        }
        _ => Error::Database(error),
    }
}

/// Moves `id` to `index` in `order`, returning its new fractional position.
///
/// When the neighbours are too close to split, every position is renumbered
/// from 1.0 so the order stays intact.
async fn move_category(
    id: i64,
    index: i64,
    order: &mut Vec<(i64, f64)>,
    transaction: &mut Transaction<'_, Sqlite>,
) -> Result<f64> {
    order.retain(|(existing, _)| *existing != id);
    let index = index.clamp(0, order.len() as i64) as usize;

    match position_between(order, index) {
        Some(position) => Ok(position),
        None => {
            order.insert(index, (id, 0.0));
            for (index, (existing, position)) in order.iter_mut().enumerate() {
                *position = index as f64 + 1.0;
                sqlx::query("UPDATE categories SET position = ? WHERE id = ?")
                    .bind(*position)
                    .bind(*existing)
                    .execute(&mut **transaction)
                    .await?;
            }
            Ok(order[index].1)
        }
    }
}

/// Moves a feed to `index` within its category, returning its new fractional
/// position. When the neighbours are too close to split, every position in the
/// category is renumbered from 1.0 so the order stays intact.
async fn move_feed(
    id: i64,
    category_id: i64,
    index: i64,
    transaction: &mut Transaction<'_, Sqlite>,
) -> Result<f64> {
    let mut order: Vec<(i64, f64)> = sqlx::query_as(
        "SELECT id, position FROM feeds WHERE category_id = ? ORDER BY position ASC, id ASC",
    )
    .bind(category_id)
    .fetch_all(&mut **transaction)
    .await?;
    order.retain(|(existing, _)| *existing != id);
    let index = index.clamp(0, order.len() as i64) as usize;

    match position_between(&order, index) {
        Some(position) => Ok(position),
        None => {
            order.insert(index, (id, 0.0));
            for (index, (existing, position)) in order.iter_mut().enumerate() {
                *position = index as f64 + 1.0;
                sqlx::query("UPDATE feeds SET position = ? WHERE id = ?")
                    .bind(*position)
                    .bind(*existing)
                    .execute(&mut **transaction)
                    .await?;
            }
            Ok(order[index].1)
        }
    }
}

/// The position that appends a feed to the bottom of its category.
async fn append_feed_position(
    category_id: i64,
    transaction: &mut Transaction<'_, Sqlite>,
) -> Result<f64> {
    let position: f64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(position), 0.0) + 1.0 FROM feeds WHERE category_id = ?",
    )
    .bind(category_id)
    .fetch_one(&mut **transaction)
    .await?;
    Ok(position)
}

/// The position that puts an item at `index` in `order`, if the gap is wide enough.
fn position_between(order: &[(i64, f64)], index: usize) -> Option<f64> {
    let previous = index.checked_sub(1).map(|previous| order[previous].1);
    let next = order.get(index).map(|(_, position)| *position);
    match (previous, next) {
        (None, None) => Some(1.0),
        (None, Some(next)) => Some(next - 1.0),
        (Some(previous), None) => Some(previous + 1.0),
        (Some(previous), Some(next)) => {
            let middle = (previous + next) / 2.0;
            (middle > previous && middle < next).then_some(middle)
        }
    }
}

/// A database file in its own temporary directory, removed when dropped.
#[cfg(test)]
pub(crate) struct TempDatabase {
    directory: PathBuf,
}

#[cfg(test)]
impl TempDatabase {
    pub(crate) fn new(name: &str) -> Self {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("the clock is after the Unix epoch")
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "oxide-reader-{name}-{}-{unique}",
            std::process::id()
        ));
        std::fs::create_dir_all(&directory).expect("the temporary directory is created");
        Self { directory }
    }

    pub(crate) fn url(&self) -> String {
        format!(
            "sqlite://{}",
            self.directory.join("oxide-reader.db").display()
        )
    }
}

#[cfg(test)]
impl Drop for TempDatabase {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn connecting_creates_the_schema() {
        let temporary = TempDatabase::new("schema");
        let db = Db::connect(&temporary.url())
            .await
            .expect("the database opens");

        let tables: Vec<String> =
            sqlx::query_scalar("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
                .fetch_all(&db.pool)
                .await
                .expect("the schema is readable");

        assert!(tables.contains(&"feeds".to_owned()), "{tables:?}");
        assert!(tables.contains(&"entries".to_owned()), "{tables:?}");
        assert!(tables.contains(&"categories".to_owned()), "{tables:?}");
        assert!(
            tables.contains(&"_sqlx_migrations".to_owned()),
            "{tables:?}"
        );
        db.ping().await.expect("the database answers");
    }

    #[tokio::test]
    async fn connecting_again_does_not_reapply_migrations() {
        let temporary = TempDatabase::new("migrations");
        drop(
            Db::connect(&temporary.url())
                .await
                .expect("the first connection opens"),
        );

        let db = Db::connect(&temporary.url())
            .await
            .expect("the second connection opens");
        let applied: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM _sqlx_migrations")
            .fetch_one(&db.pool)
            .await
            .expect("the migration history is readable");
        let defined = sqlx::migrate!("./migrations").iter().count() as i64;

        assert_eq!(applied, defined);
    }

    #[tokio::test]
    async fn check_new_feed_rejects_duplicates_and_unknown_categories() {
        let temporary = TempDatabase::new("check-new-feed");
        let db = Db::connect(&temporary.url())
            .await
            .expect("the database opens");
        db.create_feed(
            "https://example.com/feed",
            UNCATEGORIZED_ID,
            &FeedDetails::default(),
        )
        .await
        .expect("the feed is inserted");

        assert!(matches!(
            db.check_new_feed("https://example.com/feed", UNCATEGORIZED_ID)
                .await,
            Err(Error::Conflict("a feed with that URL already exists"))
        ));
        assert!(matches!(
            db.check_new_feed("https://example.com/other", 999).await,
            Err(Error::BadRequest("category not found"))
        ));
        db.check_new_feed("https://example.com/other", UNCATEGORIZED_ID)
            .await
            .expect("a new URL and existing category are accepted");
    }

    #[tokio::test]
    async fn strict_tables_reject_mistyped_values() {
        let temporary = TempDatabase::new("strict");
        let db = Db::connect(&temporary.url())
            .await
            .expect("the database opens");

        let result = sqlx::query("INSERT INTO feeds (url, position) VALUES (X'00', 1.0)")
            .execute(&db.pool)
            .await;

        assert!(result.is_err(), "STRICT tables reject a BLOB URL");
    }

    #[tokio::test]
    async fn entries_are_saved_and_updated_by_guid() {
        let temporary = TempDatabase::new("entries-save");
        let db = Db::connect(&temporary.url())
            .await
            .expect("the database opens");

        let entry = EntryDetails {
            guid: "entry-1".to_owned(),
            url: Some("https://example.com/first".to_owned()),
            title: Some("First".to_owned()),
            author: Some("Jane".to_owned()),
            content: Some("<p>Hello</p>".to_owned()),
            published_at: Some("2025-12-01T10:00:00Z".to_owned()),
        };
        let feed = db
            .create_feed(
                "https://example.com/feed",
                UNCATEGORIZED_ID,
                &FeedDetails {
                    entries: vec![entry.clone()],
                    ..FeedDetails::default()
                },
            )
            .await
            .expect("the feed and its entry are inserted");

        let stored = db
            .stored_entries(feed.id)
            .await
            .expect("the entries are readable");
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].guid, "entry-1");
        assert_eq!(stored[0].author.as_deref(), Some("Jane"));
        assert_eq!(stored[0].content.as_deref(), Some("<p>Hello</p>"));

        db.save_entries(
            feed.id,
            &[EntryDetails {
                title: Some("Updated".to_owned()),
                content: Some("<p>Updated</p>".to_owned()),
                ..entry
            }],
        )
        .await
        .expect("the entry is updated");

        let stored = db
            .stored_entries(feed.id)
            .await
            .expect("the entries are readable");
        assert_eq!(stored.len(), 1, "the same guid is not duplicated");
        assert_eq!(stored[0].title.as_deref(), Some("Updated"));
        assert_eq!(stored[0].content.as_deref(), Some("<p>Updated</p>"));
    }

    #[tokio::test]
    async fn feeds_become_due_after_their_refresh_interval() {
        let temporary = TempDatabase::new("feeds-due");
        let db = Db::connect(&temporary.url())
            .await
            .expect("the database opens");
        let feed = db
            .create_feed(
                "https://example.com/feed",
                UNCATEGORIZED_ID,
                &FeedDetails::default(),
            )
            .await
            .expect("the feed is inserted");

        assert!(
            db.due_feeds()
                .await
                .expect("due feeds are readable")
                .is_empty(),
            "a feed fetched just now is not due"
        );

        // The default interval is one hour.
        sqlx::query(
            "UPDATE feeds
             SET refreshed_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-61 minutes')",
        )
        .execute(&db.pool)
        .await
        .expect("the refresh time is moved back");
        let due = db.due_feeds().await.expect("due feeds are readable");
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].id, feed.id);

        db.mark_feed_refreshed(feed.id, None)
            .await
            .expect("the attempt is recorded");
        assert!(
            db.due_feeds()
                .await
                .expect("due feeds are readable")
                .is_empty(),
            "recording the attempt restarts the interval"
        );

        // A feed's own refresh_interval replaces the default.
        sqlx::query(
            "UPDATE feeds
             SET refresh_interval = 5,
                 refreshed_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-6 minutes')",
        )
        .execute(&db.pool)
        .await
        .expect("the refresh time is shortened");
        assert_eq!(
            db.due_feeds().await.expect("due feeds are readable").len(),
            1
        );
    }

    #[tokio::test]
    async fn entries_are_removed_with_their_feed() {
        let temporary = TempDatabase::new("cascade");
        let db = Db::connect(&temporary.url())
            .await
            .expect("the database opens");

        let feed_id: i64 = sqlx::query_scalar(
            "INSERT INTO feeds (url, position) VALUES ('https://example.com/feed', 1.0) RETURNING id",
        )
        .fetch_one(&db.pool)
        .await
        .expect("the feed is inserted");
        sqlx::query("INSERT INTO entries (feed_id, guid) VALUES (?, 'entry-1')")
            .bind(feed_id)
            .execute(&db.pool)
            .await
            .expect("the entry is inserted");
        sqlx::query("DELETE FROM feeds WHERE id = ?")
            .bind(feed_id)
            .execute(&db.pool)
            .await
            .expect("the feed is deleted");

        let entries: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM entries")
            .fetch_one(&db.pool)
            .await
            .expect("entries are countable");
        assert_eq!(entries, 0);
    }

    #[tokio::test]
    async fn favorite_entries_use_the_favorite_index() {
        let temporary = TempDatabase::new("favorite-plan");
        let db = Db::connect(&temporary.url())
            .await
            .expect("the database opens");

        let plan: Vec<(i64, i64, i64, String)> = sqlx::query_as(
            "EXPLAIN QUERY PLAN
             SELECT e.id, e.feed_id, e.title, e.url, e.author, e.content,
                    e.published_at, e.favorite
             FROM entries e
             WHERE 1 = 1 AND e.favorite = 1
             ORDER BY e.sort_key DESC, e.id DESC LIMIT ?",
        )
        .bind(10_i64)
        .fetch_all(&db.pool)
        .await
        .expect("the query plan is readable");

        assert!(
            plan.iter()
                .any(|(_, _, _, detail)| detail.contains("entries_by_favorite")),
            "{plan:?}"
        );
    }

    #[tokio::test]
    async fn feeds_keep_their_optional_settings_null_by_default() {
        let temporary = TempDatabase::new("feed-defaults");
        let db = Db::connect(&temporary.url())
            .await
            .expect("the database opens");

        let settings: (Option<i64>, Option<String>, Option<String>, Option<String>) =
            sqlx::query_as(
                "INSERT INTO feeds (url, position) VALUES ('https://example.com/feed', 1.0)
                 RETURNING refresh_interval, user_agent, favicon, favicon_mime_type",
            )
            .fetch_one(&db.pool)
            .await
            .expect("the feed is inserted");

        assert_eq!(settings, (None, None, None, None));
    }

    #[tokio::test]
    async fn repeatedly_moving_feeds_renumbers_them_to_keep_the_order() {
        let temporary = TempDatabase::new("feeds-rebalance");
        let db = Db::connect(&temporary.url())
            .await
            .expect("the database opens");

        for url in [
            "https://example.com/1",
            "https://example.com/2",
            "https://example.com/3",
            "https://example.com/4",
        ] {
            db.create_feed(url, UNCATEGORIZED_ID, &FeedDetails::default())
                .await
                .expect("the feed is inserted");
        }

        let update = UpdateFeed {
            url: None,
            title: None,
            site_url: None,
            description: None,
            category_id: None,
            refresh_interval: None,
            user_agent: None,
            favicon: None,
            favicon_mime_type: None,
            index: Some(2),
        };
        let mut renumbered = false;

        // Each move halves the gap before the second position, so after enough
        // moves the midpoint no longer fits and the list is renumbered from 1.0.
        for _ in 0..80 {
            let id: i64 = sqlx::query_scalar(
                "SELECT id FROM feeds ORDER BY position ASC, id ASC LIMIT 1 OFFSET 3",
            )
            .fetch_one(&db.pool)
            .await
            .expect("the last feed is readable");
            db.update_feed(id, &update, None)
                .await
                .expect("the feed moves");

            let positions: Vec<f64> =
                sqlx::query_scalar("SELECT position FROM feeds ORDER BY position ASC, id ASC")
                    .fetch_all(&db.pool)
                    .await
                    .expect("the positions are readable");
            if positions == [1.0, 2.0, 3.0, 4.0] {
                renumbered = true;
                break;
            }
        }

        assert!(
            renumbered,
            "the positions never collapsed and were renumbered"
        );
    }

    #[tokio::test]
    async fn connecting_creates_the_uncategorized_category() {
        let temporary = TempDatabase::new("uncategorized");
        let db = Db::connect(&temporary.url())
            .await
            .expect("the database opens");

        let category: (i64, String, f64) =
            sqlx::query_as("SELECT id, name, position FROM categories")
                .fetch_one(&db.pool)
                .await
                .expect("the default category is readable");

        assert_eq!(category, (0, "Uncategorized".to_owned(), 1.0));
    }

    #[tokio::test]
    async fn deleting_a_category_moves_its_feeds_to_uncategorized() {
        let temporary = TempDatabase::new("category-cascade");
        let db = Db::connect(&temporary.url())
            .await
            .expect("the database opens");

        let category_id: i64 = sqlx::query_scalar(
            "INSERT INTO categories (name, position) VALUES ('News', 2.0) RETURNING id",
        )
        .fetch_one(&db.pool)
        .await
        .expect("the category is inserted");
        sqlx::query(
            "INSERT INTO feeds (url, category_id, position) VALUES ('https://example.com/feed', ?, 1.0)",
        )
            .bind(category_id)
            .execute(&db.pool)
            .await
            .expect("the feed is inserted");
        sqlx::query("DELETE FROM categories WHERE id = ?")
            .bind(category_id)
            .execute(&db.pool)
            .await
            .expect("the category is deleted");

        let category: i64 = sqlx::query_scalar(
            "SELECT category_id FROM feeds WHERE url = 'https://example.com/feed'",
        )
        .fetch_one(&db.pool)
        .await
        .expect("the feed is readable");
        assert_eq!(category, 0);
    }
}
