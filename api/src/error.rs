//! Errors returned by the API and how they become HTTP responses.
//!
//! Every fallible operation in the API returns [`Result`], and every failure is
//! an [`Error`]. The [`IntoResponse`] implementation below is the single place
//! that decides the status code and JSON body an error is reported with, so no
//! handler has to build its own error response.

use std::io;

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;
use utoipa::ToSchema;

/// The result type every fallible API operation returns.
pub(crate) type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    /// Nothing in the API serves the request; the message says what was missing.
    #[error("{0}")]
    NotFound(&'static str),

    /// The request addressed a known route with a method it does not answer.
    #[error("method not allowed")]
    MethodNotAllowed,

    /// The request is well formed but its values are not acceptable.
    #[error("{0}")]
    BadRequest(&'static str),

    /// The request conflicts with something that already exists.
    #[error("{0}")]
    Conflict(&'static str),

    /// The listening socket could not be bound.
    #[error("failed to bind {address}: {source}")]
    Bind {
        address: &'static str,
        #[source]
        source: io::Error,
    },

    /// The server stopped accepting requests.
    #[error("server stopped with an error: {0}")]
    Serve(#[from] io::Error),

    /// A feed could not be downloaded from the URL the request supplied.
    #[error("could not fetch feed: {0}")]
    FetchFeed(#[from] reqwest::Error),

    /// The response from the feed URL is not a feed feed-rs understands.
    #[error("could not parse feed: {0}")]
    ParseFeed(#[from] feed_rs::parser::ParseFeedError),

    /// The feed is larger than the API accepts, in megabytes.
    #[error("feed is larger than {0} MB")]
    FeedTooLarge(usize),

    /// The database could not be opened or queried.
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),

    /// The database schema could not be brought up to date.
    #[error("database migration failed: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
}

/// The JSON body every error response carries.
#[derive(Serialize, ToSchema)]
pub(crate) struct ErrorBody {
    pub(crate) error: String,
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let status = match self {
            Self::NotFound(_) => StatusCode::NOT_FOUND,
            Self::MethodNotAllowed => StatusCode::METHOD_NOT_ALLOWED,
            Self::BadRequest(_) => StatusCode::BAD_REQUEST,
            Self::FetchFeed(_) | Self::ParseFeed(_) | Self::FeedTooLarge(_) => {
                StatusCode::BAD_REQUEST
            }
            Self::Conflict(_) => StatusCode::CONFLICT,
            // A variant that is not a known client error is the server's fault;
            // variants added later fall here unless they map an explicit status.
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        (
            status,
            Json(ErrorBody {
                error: self.to_string(),
            }),
        )
            .into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use http_body_util::BodyExt;

    async fn body(response: Response) -> Vec<u8> {
        response
            .into_body()
            .collect()
            .await
            .expect("error responses have a body")
            .to_bytes()
            .to_vec()
    }

    #[tokio::test]
    async fn errors_are_json_with_their_status() {
        let response = Error::NotFound("not found").into_response();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert_eq!(response.headers()["content-type"], "application/json");
        assert_eq!(body(response).await, br#"{"error":"not found"}"#);

        let response = Error::MethodNotAllowed.into_response();
        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
        assert_eq!(response.headers()["content-type"], "application/json");

        let response = Error::BadRequest("bad value").into_response();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(body(response).await, br#"{"error":"bad value"}"#);

        let response = Error::Conflict("already there").into_response();
        assert_eq!(response.status(), StatusCode::CONFLICT);
        assert_eq!(body(response).await, br#"{"error":"already there"}"#);

        let response = Error::FeedTooLarge(10).into_response();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            body(response).await,
            br#"{"error":"feed is larger than 10 MB"}"#
        );
    }

    #[tokio::test]
    async fn server_errors_are_internal_server_errors() {
        let response = Error::Bind {
            address: "0.0.0.0:3000",
            source: io::Error::other("in use"),
        }
        .into_response();
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);

        let response = Error::Serve(io::Error::other("stopped")).into_response();
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);

        let response = Error::Database(sqlx::Error::RowNotFound).into_response();
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);

        let response =
            Error::Migrate(sqlx::migrate::MigrateError::VersionMissing(1)).into_response();
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    }

    #[test]
    fn display_names_the_failure() {
        assert_eq!(Error::NotFound("nope").to_string(), "nope");
        assert_eq!(Error::MethodNotAllowed.to_string(), "method not allowed");
        assert_eq!(Error::BadRequest("bad value").to_string(), "bad value");
        assert_eq!(
            Error::Conflict("already there").to_string(),
            "already there"
        );
        assert_eq!(
            Error::FeedTooLarge(10).to_string(),
            "feed is larger than 10 MB"
        );
        assert_eq!(
            Error::Bind {
                address: "0.0.0.0:3000",
                source: io::Error::other("in use"),
            }
            .to_string(),
            "failed to bind 0.0.0.0:3000: in use"
        );
        assert_eq!(
            Error::Serve(io::Error::other("stopped")).to_string(),
            "server stopped with an error: stopped"
        );
        assert_eq!(
            Error::Database(sqlx::Error::RowNotFound).to_string(),
            "database error: no rows returned by a query that expected to return at least one row"
        );
        assert_eq!(
            Error::Migrate(sqlx::migrate::MigrateError::VersionMissing(1)).to_string(),
            "database migration failed: migration 1 was previously applied but is missing in the resolved migrations"
        );
    }
}
