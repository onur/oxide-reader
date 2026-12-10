//! The entries downloaded from feeds and their HTTP handlers.

use std::sync::Arc;

use axum::{
    Json,
    extract::{FromRequestParts, Path, Query, State},
    http::request::Parts,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::{
    db::Db,
    error::{Error, ErrorBody, Result},
};

/// An entry downloaded from a feed, as shown in the reader.
#[derive(Debug, Serialize, ToSchema, sqlx::FromRow)]
pub(crate) struct Entry {
    pub id: i64,
    pub feed_id: i64,
    pub title: Option<String>,
    pub url: Option<String>,
    pub author: Option<String>,
    pub content: Option<String>,
    /// ISO 8601 (RFC 3339) in UTC.
    pub published_at: Option<String>,
    /// When the entry was marked as read, as ISO 8601 (RFC 3339) in UTC;
    /// null while it is unread.
    pub read_at: Option<String>,
    /// Whether the user marked the entry as a favorite.
    pub favorite: bool,
}

/// The body of `PATCH /api/entries/{id}`.
#[derive(Deserialize, ToSchema)]
pub(crate) struct UpdateEntry {
    /// Mark the entry as a favorite, or clear the mark.
    pub favorite: Option<bool>,
    /// Mark the entry as read, or as unread.
    pub read: Option<bool>,
}

/// One page of entries and the cursor that fetches the next one.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct EntryPage {
    pub entries: Vec<Entry>,
    /// Pass as `cursor` to fetch the next page; null on the last page.
    pub next_cursor: Option<String>,
}

/// Where a page starts: the sort key and id of the entry before it.
pub(crate) struct EntryCursor {
    pub sort_key: String,
    pub id: i64,
}

/// The most entries a request returns when it does not ask for a limit.
const DEFAULT_ENTRY_LIMIT: i64 = 100;

/// The most entries a request can ask for.
const MAX_ENTRY_LIMIT: i64 = 200;

/// Which entries to list: all of them, those of one feed, those of one
/// category, only favorites, or only read or unread entries. All filters can be
/// given at once.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct EntryFilter {
    /// Only the entries of this feed.
    pub feed_id: Option<i64>,
    /// Only the entries of the feeds in this category.
    pub category_id: Option<i64>,
    /// When true, only favorite entries; when false, only non-favorite entries.
    pub favorite: Option<bool>,
    /// When true, only read entries; when false, only unread entries.
    pub read: Option<bool>,
    /// The most entries to return; defaults to 100 and never exceeds 200.
    pub limit: Option<i64>,
    /// Return the entries after this cursor, as returned in `next_cursor`.
    pub cursor: Option<String>,
}

/// The number of entries to return, with the default and the upper bound applied.
fn entry_limit(limit: Option<i64>) -> i64 {
    limit
        .unwrap_or(DEFAULT_ENTRY_LIMIT)
        .clamp(1, MAX_ENTRY_LIMIT)
}

/// Extracts [`EntryFilter`], reporting a malformed query through [`Error`] so
/// the response carries the JSON [`ErrorBody`] like every other API error.
pub(crate) struct EntriesQuery(pub EntryFilter);

impl<S: Send + Sync> FromRequestParts<S> for EntriesQuery {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let Query(filter) = Query::<EntryFilter>::from_request_parts(parts, state)
            .await
            .map_err(|_| {
                Error::BadRequest(
                    "feed_id and category_id must be numbers and favorite and read booleans",
                )
            })?;
        Ok(Self(filter))
    }
}

/// Encodes the sort key of the last entry on a page into an opaque cursor.
fn encode_cursor(entry: &Entry) -> String {
    let key = format!(
        "{}\n{}",
        entry.published_at.as_deref().unwrap_or(""),
        entry.id
    );
    URL_SAFE_NO_PAD.encode(key)
}

/// Decodes a cursor returned by [`encode_cursor`].
fn decode_cursor(cursor: &str) -> Result<EntryCursor> {
    URL_SAFE_NO_PAD
        .decode(cursor)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .and_then(|text| {
            let (sort_key, id) = text.split_once('\n')?;
            let id = id.parse().ok()?;
            Some(EntryCursor {
                sort_key: sort_key.to_owned(),
                id,
            })
        })
        .ok_or(Error::BadRequest("cursor is not valid"))
}

#[utoipa::path(
    get,
    path = "/api/entries",
    operation_id = "listEntries",
    params(EntryFilter),
    responses(
        (status = 200, description = "A page of entries, newest first", body = EntryPage),
        (status = 400, description = "A query parameter is not valid", body = ErrorBody),
        (status = 500, description = "The entries could not be read", body = ErrorBody)
    )
)]
pub(crate) async fn list(
    State(database): State<Arc<Db>>,
    EntriesQuery(filter): EntriesQuery,
) -> Result<Json<EntryPage>> {
    let limit = entry_limit(filter.limit);
    let cursor = filter.cursor.as_deref().map(decode_cursor).transpose()?;
    let mut entries = database
        .list_entries(
            filter.feed_id,
            filter.category_id,
            filter.favorite,
            filter.read,
            cursor.as_ref(),
            limit + 1,
        )
        .await?;
    let has_more = entries.len() as i64 > limit;
    entries.truncate(limit as usize);
    let next_cursor = if has_more {
        entries.last().map(encode_cursor)
    } else {
        None
    };
    Ok(Json(EntryPage {
        entries,
        next_cursor,
    }))
}

#[utoipa::path(
    patch,
    path = "/api/entries/{id}",
    operation_id = "updateEntry",
    params(("id" = i64, Path, description = "Identifier of the entry to update")),
    request_body = UpdateEntry,
    responses(
        (status = 200, description = "Entry updated", body = Entry),
        (status = 404, description = "No entry has that identifier", body = ErrorBody)
    )
)]
pub(crate) async fn update(
    State(database): State<Arc<Db>>,
    Path(id): Path<i64>,
    Json(update): Json<UpdateEntry>,
) -> Result<Json<Entry>> {
    let entry = database
        .update_entry(id, update.favorite, update.read)
        .await?;
    Ok(Json(entry))
}
