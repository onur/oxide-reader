//! The feeds the reader follows and their HTTP handlers.

use std::sync::Arc;

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::{Deserialize, Deserializer, Serialize};
use utoipa::ToSchema;

use crate::{
    db::Db,
    error::{Error, ErrorBody, Result},
    feed_fetch, refresh,
};

/// A feed and the settings it is fetched with.
#[derive(Debug, Serialize, ToSchema, sqlx::FromRow)]
pub(crate) struct Feed {
    pub id: i64,
    pub url: String,
    pub title: Option<String>,
    pub site_url: Option<String>,
    pub description: Option<String>,
    pub category_id: i64,
    pub refresh_interval: Option<i64>,
    pub user_agent: Option<String>,
    pub favicon: Option<String>,
    pub favicon_mime_type: Option<String>,
    pub position: f64,
    /// Why the last refresh attempt failed; NULL when it succeeded.
    pub refresh_error_message: Option<String>,
}

/// The body of `POST /api/feeds`. The optional feed settings keep their defaults.
#[derive(Deserialize, ToSchema)]
pub(crate) struct CreateFeed {
    pub url: String,
    pub category_id: i64,
}

/// The body of `PATCH /api/feeds/{id}`. Omitted fields are left alone; sending
/// `null` clears a nullable setting back to its default.
#[derive(Deserialize, ToSchema)]
pub(crate) struct UpdateFeed {
    pub url: Option<String>,
    #[serde(default, deserialize_with = "deserialize_some")]
    pub title: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_some")]
    pub site_url: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_some")]
    pub description: Option<Option<String>>,
    pub category_id: Option<i64>,
    #[serde(default, deserialize_with = "deserialize_some")]
    pub refresh_interval: Option<Option<i64>>,
    #[serde(default, deserialize_with = "deserialize_some")]
    pub user_agent: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_some")]
    pub favicon: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_some")]
    pub favicon_mime_type: Option<Option<String>>,
    /// Zero-based index within the feed's category, with the feed removed;
    /// indexes past the end append. The response carries the resulting
    /// `Feed.position`.
    pub index: Option<i64>,
}

/// Rejects a feed URL that is empty after trimming.
pub(crate) fn feed_url(url: &str) -> Result<&str> {
    let url = url.trim();
    if url.is_empty() {
        return Err(Error::BadRequest("feed url must not be empty"));
    }
    Ok(url)
}

/// Rejects a refresh interval shorter than one minute.
pub(crate) fn validate_refresh_interval(interval: Option<Option<i64>>) -> Result<()> {
    if let Some(Some(minutes)) = interval
        && minutes < 1
    {
        return Err(Error::BadRequest(
            "refresh interval must be at least 1 minute",
        ));
    }
    Ok(())
}

/// Deserializes a present field into `Some`, so `null` stays distinguishable
/// from an omitted field.
fn deserialize_some<'de, T, D>(deserializer: D) -> std::result::Result<Option<T>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    T::deserialize(deserializer).map(Some)
}

#[utoipa::path(
    get,
    path = "/api/feeds",
    operation_id = "listFeeds",
    responses(
        (status = 200, description = "Every feed, grouped by category and in display order", body = Vec<Feed>)
    )
)]
pub(crate) async fn list(State(database): State<Arc<Db>>) -> Result<Json<Vec<Feed>>> {
    Ok(Json(database.list_feeds().await?))
}

#[utoipa::path(
    post,
    path = "/api/feeds",
    operation_id = "createFeed",
    request_body = CreateFeed,
    responses(
        (status = 201, description = "Feed created", body = Feed),
        (status = 400, description = "The URL is empty, cannot be fetched or parsed, the feed is larger than 10 MB, or the category does not exist", body = ErrorBody),
        (status = 409, description = "A feed with that URL already exists", body = ErrorBody)
    )
)]
pub(crate) async fn create(
    State(database): State<Arc<Db>>,
    Json(feed): Json<CreateFeed>,
) -> Result<(StatusCode, Json<Feed>)> {
    let url = feed_url(&feed.url)?;
    database.check_new_feed(url, feed.category_id).await?;
    let details = feed_fetch::fetch(url, None).await?;
    let feed = database
        .create_feed(url, feed.category_id, &details)
        .await?;
    Ok((StatusCode::CREATED, Json(feed)))
}

#[utoipa::path(
    patch,
    path = "/api/feeds/{id}",
    operation_id = "updateFeed",
    params(("id" = i64, Path, description = "Identifier of the feed to update")),
    request_body = UpdateFeed,
    responses(
        (status = 200, description = "Feed updated", body = Feed),
        (status = 400, description = "The URL is empty, cannot be fetched or parsed, the feed is larger than 10 MB, the category does not exist, or the refresh interval is shorter than 1 minute", body = ErrorBody),
        (status = 404, description = "No feed has that identifier", body = ErrorBody),
        (status = 409, description = "A feed with that URL already exists", body = ErrorBody)
    )
)]
pub(crate) async fn update(
    State(database): State<Arc<Db>>,
    Path(id): Path<i64>,
    Json(update): Json<UpdateFeed>,
) -> Result<Json<Feed>> {
    let url = update.url.as_deref().map(feed_url).transpose()?;
    validate_refresh_interval(update.refresh_interval)?;

    let fetched = if let Some(url) = url {
        let current = database
            .check_feed_update(id, url, update.category_id)
            .await?;
        if url != current.url {
            let user_agent = match &update.user_agent {
                Some(user_agent) => user_agent.as_deref(),
                None => current.user_agent.as_deref(),
            };
            Some(feed_fetch::fetch(url, user_agent).await?)
        } else {
            None
        }
    } else {
        None
    };

    let feed = database.update_feed(id, &update, fetched.as_ref()).await?;
    Ok(Json(feed))
}

#[utoipa::path(
    post,
    path = "/api/feeds/{id}/refresh",
    operation_id = "refreshFeed",
    params(("id" = i64, Path, description = "Identifier of the feed to refresh")),
    responses(
        (status = 200, description = "Feed refreshed", body = Feed),
        (status = 400, description = "The feed cannot be fetched or parsed or is larger than 10 MB", body = ErrorBody),
        (status = 404, description = "No feed has that identifier", body = ErrorBody)
    )
)]
pub(crate) async fn refresh(
    State(database): State<Arc<Db>>,
    Path(id): Path<i64>,
) -> Result<Json<Feed>> {
    let feed = database.refresh_feed(id).await?;
    refresh::refresh_feed(&database, &feed).await?;
    Ok(Json(database.get_feed(id).await?))
}

#[utoipa::path(
    delete,
    path = "/api/feeds/{id}",
    operation_id = "deleteFeed",
    params(("id" = i64, Path, description = "Identifier of the feed to delete")),
    responses(
        (status = 204, description = "Feed deleted"),
        (status = 404, description = "No feed has that identifier", body = ErrorBody)
    )
)]
pub(crate) async fn delete(
    State(database): State<Arc<Db>>,
    Path(id): Path<i64>,
) -> Result<StatusCode> {
    database.delete_feed(id).await?;
    Ok(StatusCode::NO_CONTENT)
}
