use std::sync::Arc;

use axum::{
    Json, Router,
    extract::State,
    middleware,
    response::Html,
    routing::{get, patch, post},
};
use log::{error, info};
use serde::Serialize;
use tower_http::compression::CompressionLayer;
use utoipa::{OpenApi, ToSchema};

mod categories;
mod dates;
mod db;
mod entries;
mod error;
mod feed_fetch;
mod feeds;
mod logging;
mod opml;
mod refresh;
mod sanitize;
mod ui;

use db::Db;
use error::{Error, Result};

/// The address the API binds; the Vite dev server proxies `/api` here.
const ADDR: &str = "0.0.0.0:3000";

#[derive(Serialize, ToSchema)]
struct HealthResponse {
    status: &'static str,
}

#[utoipa::path(
    get,
    path = "/api/health",
    responses(
        (status = 200, description = "Service is healthy", body = HealthResponse)
    )
)]
async fn health(State(database): State<Arc<Db>>) -> Result<Json<HealthResponse>> {
    database.ping().await?;
    Ok(Json(HealthResponse { status: "ok" }))
}

#[derive(OpenApi)]
#[openapi(
    paths(
        health,
        categories::list,
        categories::create,
        categories::update,
        categories::delete,
        feeds::list,
        feeds::create,
        feeds::update,
        feeds::refresh,
        feeds::delete,
        opml::import,
        entries::list,
        entries::update
    ),
    components(schemas(
        HealthResponse,
        categories::Category,
        categories::CreateCategory,
        categories::UpdateCategory,
        feeds::Feed,
        feeds::CreateFeed,
        feeds::UpdateFeed,
        opml::OpmlImportResult,
        opml::OpmlImportFailure,
        entries::Entry,
        entries::EntryPage,
        entries::UpdateEntry,
        error::ErrorBody
    ))
)]
struct ApiDoc;

async fn swagger_ui() -> Html<&'static str> {
    Html(
        r##"<!doctype html>
<html>
  <head>
    <meta charset="utf-8">
    <title>API documentation</title>
    <link rel="stylesheet" href="https://unpkg.com/swagger-ui-dist@5/swagger-ui.css">
  </head>
  <body>
    <div id="swagger-ui"></div>
    <script src="https://unpkg.com/swagger-ui-dist@5/swagger-ui-bundle.js"></script>
    <script>
      SwaggerUIBundle({ url: "/api/openapi.json", dom_id: "#swagger-ui" });
    </script>
  </body>
</html>"##,
    )
}

/// Builds the router; kept separate from [`run`] so tests can drive it directly.
fn app(database: Arc<Db>) -> Router {
    Router::new()
        .route("/api/health", get(health))
        .route(
            "/api/categories",
            get(categories::list).post(categories::create),
        )
        .route(
            "/api/categories/{id}",
            patch(categories::update).delete(categories::delete),
        )
        .route("/api/feeds", get(feeds::list).post(feeds::create))
        .route(
            "/api/feeds/{id}",
            patch(feeds::update).delete(feeds::delete),
        )
        .route("/api/feeds/{id}/refresh", post(feeds::refresh))
        .route("/api/opml/import", post(opml::import))
        .route("/api/entries", get(entries::list))
        .route("/api/entries/{id}", patch(entries::update))
        .route("/api/docs", get(swagger_ui))
        .route(
            "/api/openapi.json",
            get(|| async { Json(ApiDoc::openapi()) }),
        )
        // Everything else is the single-page app: embedded in release builds with
        // `--features embed-ui`, a JSON 404 for `/api/*` and unknown files otherwise.
        .fallback(ui::serve)
        .layer(CompressionLayer::new())
        .with_state(database)
        // Added after every route and the fallback so it logs all traffic.
        .layer(middleware::from_fn(logging::log_requests))
}

async fn run() -> Result<()> {
    if std::env::args().any(|arg| arg == "--export-openapi") {
        println!(
            "{}",
            ApiDoc::openapi()
                .to_json()
                .expect("failed to serialize OpenAPI document")
        );
        return Ok(());
    }

    logging::init();

    let database_url =
        std::env::var("DATABASE_URL").unwrap_or_else(|_| db::DEFAULT_DATABASE_URL.to_owned());
    let database = Arc::new(Db::connect(&database_url).await?);
    info!("database ready");

    // Refresh feeds in the background; the task lasts as long as the server.
    tokio::spawn(refresh::run(Arc::clone(&database)));

    let app = app(database);

    let listener = tokio::net::TcpListener::bind(ADDR)
        .await
        .map_err(|source| Error::Bind {
            address: ADDR,
            source,
        })?;
    info!("listening on http://{ADDR}");

    axum::serve(listener, app).await?;
    Ok(())
}

#[tokio::main]
async fn main() {
    if let Err(failure) = run().await {
        error!("{failure}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::Body,
        http::{
            Method, Request, StatusCode,
            header::{ACCEPT_ENCODING, CONTENT_ENCODING, CONTENT_TYPE},
        },
        response::IntoResponse,
    };
    use base64::{Engine, engine::general_purpose::STANDARD};
    use db::TempDatabase;
    use http_body_util::BodyExt;
    use serde_json::{Value, json};
    use tower::ServiceExt;

    /// The real router behind a database in its own temporary directory. The
    /// directory is returned so it outlives the test.
    async fn test_app(name: &str) -> (Router, TempDatabase) {
        let (app, temporary, _database) = test_app_with_db(name).await;
        (app, temporary)
    }

    /// Like [`test_app`], but also returns the database so a test can inspect
    /// what a request stored.
    async fn test_app_with_db(name: &str) -> (Router, TempDatabase, Arc<Db>) {
        let temporary = TempDatabase::new(name);
        let database = Arc::new(
            Db::connect(&temporary.url())
                .await
                .expect("the database opens"),
        );
        (app(Arc::clone(&database)), temporary, database)
    }

    /// A real 1x1 PNG the mock site serves, used to prove it was read and
    /// converted.
    const FAVICON: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2,
        0, 0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 224, 81, 178, 0, 0,
        0, 164, 0, 103, 152, 208, 224, 152, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];
    /// Bytes that claim to be a PNG but cannot be decoded.
    const INVALID_FAVICON: &[u8] = b"not a real icon, only the response body matters";

    async fn mock_index(State(site): State<String>) -> impl IntoResponse {
        Html(format!(
            r#"<!doctype html><html><head>
               <link rel="icon" href="{site}/favicon.png">
               </head></html>"#
        ))
    }

    async fn mock_feed(State(site): State<String>) -> impl IntoResponse {
        feed_response(&site, "/")
    }

    async fn mock_different_feed(State(site): State<String>) -> impl IntoResponse {
        let xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
            <rss version="2.0"><channel>
              <title>Other Feed</title>
              <link>{site}/other</link>
              <description>Another test feed</description>
              <item>
                <title>Other Entry</title>
                <guid isPermaLink="false">other-entry</guid>
              </item>
            </channel></rss>"#
        );
        ([(CONTENT_TYPE, "application/rss+xml")], xml)
    }

    async fn mock_feed_without_favicon(State(site): State<String>) -> impl IntoResponse {
        feed_response(&site, "/no-favicon")
    }

    async fn mock_feed_with_data_icon(State(site): State<String>) -> impl IntoResponse {
        feed_response(&site, "/data-icon")
    }

    /// An RSS feed whose channel links to `path` on the mock site.
    fn feed_response(
        site: &str,
        path: &str,
    ) -> ([(axum::http::HeaderName, &'static str); 1], String) {
        let xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
            <rss version="2.0"><channel>
              <title>Example Feed</title>
              <link>{site}{path}</link>
              <description>A test feed</description>
              <item>
                <title>First Entry</title>
                <link>{site}{path}/first</link>
                <guid isPermaLink="false">first-entry</guid>
                <pubDate>Mon, 01 Dec 2025 10:00:00 GMT</pubDate>
                <description><![CDATA[
                  <p onclick="alert(1)">Hello <strong>world</strong>
                  <script>alert(1)</script>
                  <a href="javascript:alert(1)">link</a></p>
                ]]></description>
              </item>
            </channel></rss>"#
        );
        ([(CONTENT_TYPE, "application/rss+xml")], xml)
    }

    async fn mock_site_without_favicon() -> impl IntoResponse {
        Html("<!doctype html><html><head><title>No icon</title></head></html>")
    }

    /// A site whose declared icon is a `data:` URI, which cannot be fetched.
    async fn mock_site_with_data_icon() -> impl IntoResponse {
        Html(
            r#"<!doctype html><html><head>
               <link rel="icon" href="data:image/png;base64,AAAA">
               </head></html>"#,
        )
    }

    async fn mock_favicon() -> impl IntoResponse {
        ([(CONTENT_TYPE, "image/png")], FAVICON)
    }

    async fn mock_not_a_feed() -> impl IntoResponse {
        ([(CONTENT_TYPE, "text/plain")], "this is not a feed")
    }

    async fn mock_missing() -> StatusCode {
        StatusCode::NOT_FOUND
    }

    async fn mock_error() -> StatusCode {
        StatusCode::INTERNAL_SERVER_ERROR
    }

    async fn mock_redirect() -> impl IntoResponse {
        axum::response::Redirect::temporary("/feed.xml")
    }

    /// A feed with a declared length over the limit.
    async fn mock_huge_feed() -> impl IntoResponse {
        (
            [(CONTENT_TYPE, "application/rss+xml")],
            "x".repeat(crate::feed_fetch::FEED_LIMIT + 1),
        )
    }

    /// A feed that under-declares its length and streams over the limit.
    async fn mock_streamed_huge_feed() -> impl IntoResponse {
        let chunk = vec![b'x'; crate::feed_fetch::FEED_LIMIT / 10 + 1];
        let chunks = futures_util::stream::iter(
            (0..=10).map(move |_| Ok::<_, std::io::Error>(axum::body::Bytes::from(chunk.clone()))),
        );
        (
            [(CONTENT_TYPE, "application/rss+xml")],
            Body::from_stream(chunks),
        )
    }

    async fn mock_feed_with_broken_icon(State(site): State<String>) -> impl IntoResponse {
        feed_response(&site, "/broken-icon")
    }

    async fn mock_site_with_broken_icon(State(site): State<String>) -> impl IntoResponse {
        Html(format!(
            r#"<!doctype html><html><head>
               <link rel="icon" href="{site}/broken.png">
               </head></html>"#
        ))
    }

    async fn mock_feed_with_invalid_icon(State(site): State<String>) -> impl IntoResponse {
        feed_response(&site, "/invalid-icon")
    }

    async fn mock_site_with_invalid_icon(State(site): State<String>) -> impl IntoResponse {
        Html(format!(
            r#"<!doctype html><html><head>
               <link rel="icon" href="{site}/invalid.png">
               </head></html>"#
        ))
    }

    async fn mock_invalid_favicon() -> impl IntoResponse {
        ([(CONTENT_TYPE, "image/png")], INVALID_FAVICON)
    }

    async fn mock_feed_with_large_page(State(site): State<String>) -> impl IntoResponse {
        feed_response(&site, "/large-page")
    }

    /// A site whose HTML page is larger than the favicon fetch reads, with its
    /// declared icon near the top.
    async fn mock_site_with_large_page(State(site): State<String>) -> impl IntoResponse {
        Html(format!(
            r#"<!doctype html><html><head>
               <link rel="icon" href="{site}/favicon.png">
               </head><body>{}</body></html>"#,
            "x".repeat(crate::feed_fetch::ASSET_LIMIT + 1)
        ))
    }

    async fn mock_feed_with_svg_icon(State(site): State<String>) -> impl IntoResponse {
        feed_response(&site, "/svg-icon")
    }

    async fn mock_site_with_svg_icon(State(site): State<String>) -> impl IntoResponse {
        Html(format!(
            r#"<!doctype html><html><head>
               <link rel="icon" type="image/svg+xml" href="{site}/icon.svg">
               <link rel="apple-touch-icon" href="{site}/favicon.png">
               </head></html>"#
        ))
    }

    async fn mock_svg_icon() -> impl IntoResponse {
        (
            [(CONTENT_TYPE, "image/svg+xml")],
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect width="16" height="16"/></svg>"#,
        )
    }

    /// A website serving a feed, its HTML page, and optionally a favicon, on a
    /// port the system picks so tests never depend on a fixed port or network.
    async fn feed_site(with_favicon: bool) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("the mock site binds a port");
        let site = format!(
            "http://{}",
            listener.local_addr().expect("the mock site has an address")
        );
        let favicon = if with_favicon {
            axum::routing::get(mock_favicon)
        } else {
            axum::routing::get(mock_missing)
        };
        let router = Router::new()
            .route("/", axum::routing::get(mock_index))
            .route("/favicon.png", axum::routing::get(mock_favicon))
            .route("/favicon.ico", favicon)
            .route(
                "/feed-no-favicon.xml",
                axum::routing::get(mock_feed_without_favicon),
            )
            .route(
                "/feed-data-icon.xml",
                axum::routing::get(mock_feed_with_data_icon),
            )
            .route(
                "/different-feed.xml",
                axum::routing::get(mock_different_feed),
            )
            .route("/no-favicon", axum::routing::get(mock_site_without_favicon))
            .route("/data-icon", axum::routing::get(mock_site_with_data_icon))
            .route("/not-a-feed", axum::routing::get(mock_not_a_feed))
            .route("/missing-feed", axum::routing::get(mock_missing))
            .route("/error", axum::routing::get(mock_error))
            .route("/redirect", axum::routing::get(mock_redirect))
            .route("/huge-feed", axum::routing::get(mock_huge_feed))
            .route(
                "/streamed-huge-feed",
                axum::routing::get(mock_streamed_huge_feed),
            )
            .route(
                "/feed-broken-icon.xml",
                axum::routing::get(mock_feed_with_broken_icon),
            )
            .route(
                "/broken-icon",
                axum::routing::get(mock_site_with_broken_icon),
            )
            .route("/broken.png", axum::routing::get(mock_missing))
            .route(
                "/feed-invalid-icon.xml",
                axum::routing::get(mock_feed_with_invalid_icon),
            )
            .route(
                "/invalid-icon",
                axum::routing::get(mock_site_with_invalid_icon),
            )
            .route("/invalid.png", axum::routing::get(mock_invalid_favicon))
            .route(
                "/feed-large-page.xml",
                axum::routing::get(mock_feed_with_large_page),
            )
            .route("/large-page", axum::routing::get(mock_site_with_large_page))
            .route(
                "/feed-svg-icon.xml",
                axum::routing::get(mock_feed_with_svg_icon),
            )
            .route("/svg-icon", axum::routing::get(mock_site_with_svg_icon))
            .route("/icon.svg", axum::routing::get(mock_svg_icon))
            .route("/{*path}", axum::routing::get(mock_feed))
            .with_state(site.clone());
        tokio::spawn(async move {
            axum::serve(listener, router)
                .await
                .expect("the mock site serves");
        });
        site
    }

    /// Asserts the feed carries a valid base64 PNG favicon.
    fn assert_png_favicon(feed: &Value) {
        assert_eq!(feed["favicon_mime_type"], "image/png");
        let encoded = feed["favicon"].as_str().expect("a favicon");
        let bytes = STANDARD.decode(encoded).expect("base64 favicon");
        assert_eq!(
            image::guess_format(&bytes).ok(),
            Some(image::ImageFormat::Png)
        );
        let favicon = image::load_from_memory(&bytes).expect("the favicon decodes");
        assert_eq!((favicon.width(), favicon.height()), (1, 1));
    }

    /// A `GET` request for `path`, without a body.
    fn get(path: &str) -> Request<Body> {
        empty(Method::GET, path)
    }

    /// A bodyless request for `path`.
    fn empty(method: Method, path: &str) -> Request<Body> {
        Request::builder()
            .method(method)
            .uri(path)
            .body(Body::empty())
            .expect("valid request")
    }

    /// A request for `path` carrying `body` as JSON.
    fn json_request(method: Method, path: &str, body: Value) -> Request<Body> {
        Request::builder()
            .method(method)
            .uri(path)
            .header(CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .expect("valid request")
    }

    /// Runs `request` against `app`, returning its status and body.
    async fn send(app: &Router, request: Request<Body>) -> (StatusCode, Vec<u8>) {
        let response = app
            .clone()
            .oneshot(request)
            .await
            .expect("router is infallible");
        let status = response.status();
        let body = response
            .into_body()
            .collect()
            .await
            .expect("the response has a body")
            .to_bytes()
            .to_vec();
        (status, body)
    }

    fn body_json(body: &[u8]) -> Value {
        serde_json::from_slice(body).expect("the body is JSON")
    }

    async fn list_categories(app: &Router) -> Vec<Value> {
        let (status, body) = send(app, get("/api/categories")).await;
        assert_eq!(status, StatusCode::OK);
        body_json(&body)
            .as_array()
            .cloned()
            .expect("a list of categories")
    }

    async fn list_feeds(app: &Router) -> Vec<Value> {
        let (status, body) = send(app, get("/api/feeds")).await;
        assert_eq!(status, StatusCode::OK);
        body_json(&body)
            .as_array()
            .cloned()
            .expect("a list of feeds")
    }

    async fn names(app: &Router) -> Vec<String> {
        list_categories(app)
            .await
            .iter()
            .map(|category| category["name"].as_str().expect("a name").to_owned())
            .collect()
    }

    async fn create(app: &Router, name: &str) -> Value {
        let (status, body) = send(
            app,
            json_request(Method::POST, "/api/categories", json!({ "name": name })),
        )
        .await;
        assert_eq!(
            status,
            StatusCode::CREATED,
            "{}",
            String::from_utf8_lossy(&body)
        );
        body_json(&body)
    }

    async fn create_all(app: &Router, names: &[&str]) -> Vec<i64> {
        let mut ids = Vec::new();
        for name in names {
            ids.push(create(app, name).await["id"].as_i64().expect("an id"));
        }
        ids
    }

    async fn create_feed(app: &Router, url: &str, category_id: i64) -> (StatusCode, Vec<u8>) {
        send(
            app,
            json_request(
                Method::POST,
                "/api/feeds",
                json!({ "url": url, "category_id": category_id }),
            ),
        )
        .await
    }

    async fn update_feed(app: &Router, id: i64, body: Value) -> (StatusCode, Vec<u8>) {
        send(
            app,
            json_request(Method::PATCH, &format!("/api/feeds/{id}"), body),
        )
        .await
    }

    async fn import_opml(app: &Router, body: impl Into<Body>) -> (StatusCode, Vec<u8>) {
        let request = Request::builder()
            .method(Method::POST)
            .uri("/api/opml/import")
            .header(CONTENT_TYPE, "application/xml")
            .body(body.into())
            .expect("valid request");
        send(app, request).await
    }

    #[tokio::test]
    async fn responses_are_compressed_when_gzip_is_accepted() {
        let (app, _database) = test_app("gzip").await;
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/openapi.json")
                    .header(ACCEPT_ENCODING, "gzip")
                    .body(Body::empty())
                    .expect("valid request"),
            )
            .await
            .expect("router is infallible");

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers().get(CONTENT_ENCODING),
            Some(&"gzip".parse().unwrap()),
            "the OpenAPI document is gzip encoded"
        );
    }

    #[tokio::test]
    async fn responses_stay_identity_without_accept_encoding() {
        let (app, _database) = test_app("identity").await;
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/openapi.json")
                    .body(Body::empty())
                    .expect("valid request"),
            )
            .await
            .expect("router is infallible");

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers().get(CONTENT_ENCODING), None);
    }

    #[tokio::test]
    async fn categories_are_listed_in_the_order_they_are_created() {
        let (app, _database) = test_app("categories-list").await;
        create_all(&app, &["News", "Tech", "Design"]).await;

        let categories = list_categories(&app).await;
        let positions: Vec<f64> = categories
            .iter()
            .map(|category| category["position"].as_f64().expect("a position"))
            .collect();

        assert_eq!(
            names(&app).await,
            ["Uncategorized", "News", "Tech", "Design"]
        );
        assert_eq!(positions, [1.0, 2.0, 3.0, 4.0]);
    }

    #[tokio::test]
    async fn the_uncategorized_category_is_first_and_cannot_be_deleted() {
        let (app, _database) = test_app("categories-uncategorized").await;

        let categories = list_categories(&app).await;
        assert_eq!(categories.len(), 1);
        assert_eq!(categories[0]["id"], 0);
        assert_eq!(categories[0]["name"], "Uncategorized");
        assert_eq!(categories[0]["position"], 1.0);

        let (status, body) = send(&app, empty(Method::DELETE, "/api/categories/0")).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(
            body_json(&body)["error"],
            "the Uncategorized category cannot be deleted"
        );
        assert_eq!(names(&app).await, ["Uncategorized"]);
    }

    #[tokio::test]
    async fn a_category_moves_between_its_neighbours() {
        let (app, _database) = test_app("categories-move").await;
        let ids = create_all(&app, &["News", "Tech", "Design"]).await;

        let (status, body) = send(
            &app,
            json_request(
                Method::PATCH,
                &format!("/api/categories/{}", ids[2]),
                json!({ "index": 1 }),
            ),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(body_json(&body)["position"], 1.5);
        assert_eq!(
            names(&app).await,
            ["Uncategorized", "Design", "News", "Tech"]
        );
    }

    #[tokio::test]
    async fn a_category_moves_to_the_top_and_the_bottom() {
        let (app, _database) = test_app("categories-ends").await;
        let ids = create_all(&app, &["News", "Tech", "Design"]).await;
        let design = format!("/api/categories/{}", ids[2]);

        let (status, _) = send(
            &app,
            json_request(Method::PATCH, &design, json!({ "index": 0 })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            names(&app).await,
            ["Design", "Uncategorized", "News", "Tech"]
        );

        let (status, body) = send(
            &app,
            json_request(Method::PATCH, &design, json!({ "index": 99 })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body_json(&body)["position"], 4.0);
        assert_eq!(
            names(&app).await,
            ["Uncategorized", "News", "Tech", "Design"]
        );
    }

    #[tokio::test]
    async fn moving_a_category_down_lands_it_after_the_one_it_passed() {
        let (app, _database) = test_app("categories-down").await;
        let ids = create_all(&app, &["News", "Tech", "Design", "Life"]).await;

        // The index is in the list with the category removed, so 2 puts News
        // between Design and Life rather than between Tech and Design.
        let (status, body) = send(
            &app,
            json_request(
                Method::PATCH,
                &format!("/api/categories/{}", ids[0]),
                json!({ "index": 2 }),
            ),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(body_json(&body)["position"], 3.5);
        assert_eq!(
            names(&app).await,
            ["Uncategorized", "Tech", "News", "Design", "Life"]
        );
    }

    #[tokio::test]
    async fn a_category_can_be_renamed_without_moving() {
        let (app, _database) = test_app("categories-rename").await;
        let news = create(&app, "  News  ").await;

        let (status, body) = send(
            &app,
            json_request(
                Method::PATCH,
                &format!("/api/categories/{}", news["id"].as_i64().expect("an id")),
                json!({ "name": "World" }),
            ),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        let renamed = body_json(&body);
        assert_eq!(renamed["name"], "World");
        assert_eq!(renamed["position"], news["position"]);
    }

    #[tokio::test]
    async fn deleting_a_category_removes_it() {
        let (app, _database) = test_app("categories-delete").await;
        let ids = create_all(&app, &["News", "Tech"]).await;
        let news = format!("/api/categories/{}", ids[0]);

        let (status, body) = send(&app, empty(Method::DELETE, &news)).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        assert!(body.is_empty());
        assert_eq!(names(&app).await, ["Uncategorized", "Tech"]);

        let (status, _) = send(&app, empty(Method::DELETE, &news)).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn invalid_category_requests_are_rejected() {
        let (app, _database) = test_app("categories-invalid").await;
        create(&app, "News").await;

        let (status, _) = send(
            &app,
            json_request(Method::POST, "/api/categories", json!({ "name": " " })),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);

        let (status, _) = send(
            &app,
            json_request(Method::POST, "/api/categories", json!({ "name": "News" })),
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT);

        let ids = create_all(&app, &["Tech"]).await;
        let tech = format!("/api/categories/{}", ids[0]);
        let (status, _) = send(
            &app,
            json_request(Method::PATCH, &tech, json!({ "name": "News" })),
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT);

        let (status, _) = send(
            &app,
            json_request(Method::PATCH, &tech, json!({ "name": "" })),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);

        let (status, _) = send(
            &app,
            json_request(Method::PATCH, "/api/categories/999", json!({ "index": 0 })),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn feeds_are_added_with_the_details_read_from_the_feed() {
        let (app, _database) = test_app("feeds-create").await;
        let site = feed_site(true).await;
        let url = format!("{site}/feed.xml");

        let (status, body) = create_feed(&app, &url, 0).await;
        assert_eq!(
            status,
            StatusCode::CREATED,
            "{}",
            String::from_utf8_lossy(&body)
        );
        let feed = body_json(&body);
        assert_eq!(feed["url"], url);
        assert_eq!(feed["title"], "Example Feed");
        assert_eq!(feed["site_url"], format!("{site}/"));
        assert_eq!(feed["description"], "A test feed");
        assert_png_favicon(&feed);

        let id = feed["id"].as_i64().expect("an id");
        let (status, body) = send(&app, empty(Method::DELETE, &format!("/api/feeds/{id}"))).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        assert!(body.is_empty());

        let (status, _) = send(&app, empty(Method::DELETE, &format!("/api/feeds/{id}"))).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn adding_a_feed_stores_its_sanitized_entries() {
        let (app, _database, database) = test_app_with_db("feeds-entries").await;
        let site = feed_site(true).await;

        let (status, body) = create_feed(&app, &format!("{site}/feed.xml"), 0).await;
        assert_eq!(
            status,
            StatusCode::CREATED,
            "{}",
            String::from_utf8_lossy(&body)
        );
        let feed_id = body_json(&body)["id"].as_i64().expect("an id");

        let entries = database
            .stored_entries(feed_id)
            .await
            .expect("the entries are readable");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].guid, "first-entry");
        assert!(
            entries[0]
                .url
                .as_deref()
                .is_some_and(|url| url.starts_with(&site) && url.ends_with("/first")),
            "{:?}",
            entries[0].url
        );
        assert_eq!(entries[0].title, Some("First Entry".to_owned()));
        assert_eq!(
            entries[0].published_at,
            Some("2025-12-01T10:00:00Z".to_owned())
        );
        let content = entries[0].content.as_deref().expect("content is stored");
        assert!(
            content.contains("<p>Hello <strong>world</strong>"),
            "{content}"
        );
        assert!(!content.contains("script"), "{content}");
        assert!(!content.contains("onclick"), "{content}");
        assert!(!content.contains("javascript:"), "{content}");
    }

    #[tokio::test]
    async fn refreshing_a_feed_stores_the_entries_it_gained() {
        let (_app, _database, database) = test_app_with_db("feeds-refresh").await;
        let site = feed_site(true).await;
        let url = format!("{site}/feed.xml");

        // A feed created before entries were stored, or whose feed was empty.
        let feed = database
            .create_feed(&url, 0, &feed_fetch::FeedDetails::default())
            .await
            .expect("the feed is inserted");
        assert!(
            database
                .stored_entries(feed.id)
                .await
                .expect("the entries are readable")
                .is_empty()
        );

        let refresh_feed = db::RefreshFeed {
            id: feed.id,
            url: feed.url.clone(),
            user_agent: None,
        };
        refresh::refresh_feed(&database, &refresh_feed)
            .await
            .expect("the feed refreshes");

        let entries = database
            .stored_entries(feed.id)
            .await
            .expect("the entries are readable");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].guid, "first-entry");

        // Refreshing again updates the same entry instead of duplicating it.
        refresh::refresh_feed(&database, &refresh_feed)
            .await
            .expect("the feed refreshes again");
        assert_eq!(
            database
                .stored_entries(feed.id)
                .await
                .expect("the entries are readable")
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn feeds_can_be_refreshed_on_demand() {
        let (app, _database, database) = test_app_with_db("feeds-refresh-on-demand").await;
        let site = feed_site(true).await;

        let feed = database
            .create_feed(
                &format!("{site}/feed.xml"),
                0,
                &feed_fetch::FeedDetails::default(),
            )
            .await
            .expect("the feed is inserted");
        let before = database
            .refreshed_at(feed.id)
            .await
            .expect("the refresh time is readable")
            .expect("the feed was created with a refresh time");
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;

        let (status, body) = send(
            &app,
            empty(Method::POST, &format!("/api/feeds/{}/refresh", feed.id)),
        )
        .await;

        assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
        let refreshed = body_json(&body);
        assert_eq!(refreshed["id"], feed.id);
        assert!(refreshed["refresh_error_message"].is_null());
        let entries = database
            .stored_entries(feed.id)
            .await
            .expect("the entries are readable");
        assert_eq!(entries.len(), 1);
        let after = database
            .refreshed_at(feed.id)
            .await
            .expect("the refresh time is readable")
            .expect("the refresh is recorded");
        assert_ne!(after, before, "the manual refresh updates refreshed_at");

        let (status, _) = send(&app, empty(Method::POST, "/api/feeds/999/refresh")).await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        let failing = database
            .create_feed(
                &format!("{site}/error"),
                0,
                &feed_fetch::FeedDetails::default(),
            )
            .await
            .expect("the failing feed is inserted");
        let (status, body) = send(
            &app,
            empty(Method::POST, &format!("/api/feeds/{}/refresh", failing.id)),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(
            body_json(&body)["error"]
                .as_str()
                .is_some_and(|error| error.contains("could not fetch feed")),
            "{}",
            String::from_utf8_lossy(&body)
        );
        let feeds = list_feeds(&app).await;
        let failed = feeds
            .iter()
            .find(|feed| feed["id"] == failing.id)
            .expect("the failing feed is listed");
        assert!(
            failed["refresh_error_message"]
                .as_str()
                .is_some_and(|message| message.contains("could not fetch feed")),
            "{failed}"
        );
    }

    #[tokio::test]
    async fn a_failed_refresh_is_recorded_and_a_successful_one_clears_it() {
        let (app, _database, database) = test_app_with_db("feeds-refresh-error").await;
        let site = feed_site(true).await;
        let url = format!("{site}/feed.xml");
        let feed = database
            .create_feed(&url, 0, &feed_fetch::FeedDetails::default())
            .await
            .expect("the feed is inserted");

        assert!(list_feeds(&app).await[0]["refresh_error_message"].is_null());

        let failing = db::RefreshFeed {
            id: feed.id,
            url: format!("{site}/error"),
            user_agent: None,
        };
        let before = database
            .refreshed_at(feed.id)
            .await
            .expect("the refresh time is readable")
            .expect("the feed was created with a refresh time");
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;

        assert!(refresh::refresh_feed(&database, &failing).await.is_err());

        let after = database
            .refreshed_at(feed.id)
            .await
            .expect("the refresh time is readable")
            .expect("the failed attempt is recorded");
        assert_ne!(after, before, "the failed attempt updates refreshed_at");

        let feeds = list_feeds(&app).await;
        let message = feeds[0]["refresh_error_message"]
            .as_str()
            .expect("the error is exposed");
        assert!(message.contains("could not fetch feed"), "{message}");

        let working = db::RefreshFeed {
            id: feed.id,
            url: feed.url.clone(),
            user_agent: None,
        };
        refresh::refresh_feed(&database, &working)
            .await
            .expect("the feed refreshes");

        assert!(list_feeds(&app).await[0]["refresh_error_message"].is_null());
    }

    #[tokio::test]
    async fn changing_a_feed_url_clears_its_refresh_error() {
        let (app, _database, database) = test_app_with_db("feeds-refresh-error-url").await;
        let site = feed_site(true).await;
        let (status, body) = create_feed(&app, &format!("{site}/feed.xml"), 0).await;
        assert_eq!(
            status,
            StatusCode::CREATED,
            "{}",
            String::from_utf8_lossy(&body)
        );
        let id = body_json(&body)["id"].as_i64().expect("an id");

        database
            .mark_feed_refreshed(id, Some("could not fetch feed: boom"))
            .await
            .expect("the error is stored");

        // Editing other fields keeps the error.
        let (status, _) = update_feed(&app, id, json!({ "title": "Renamed" })).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            list_feeds(&app).await[0]["refresh_error_message"],
            "could not fetch feed: boom"
        );
        assert!(
            database
                .due_feeds()
                .await
                .expect("due feeds are readable")
                .is_empty(),
            "a feed refreshed just now is not due"
        );

        // The stored error describes a URL that is no longer fetched. The new
        // URL is fetched immediately, clearing the error and refreshing the feed.
        let (status, _) =
            update_feed(&app, id, json!({ "url": format!("{site}/other.xml") })).await;
        assert_eq!(status, StatusCode::OK);
        assert!(list_feeds(&app).await[0]["refresh_error_message"].is_null());
        assert!(
            !database
                .due_feeds()
                .await
                .expect("due feeds are readable")
                .iter()
                .any(|feed| feed.id == id),
            "the newly fetched feed is not due right away"
        );
    }

    #[tokio::test]
    async fn changing_a_feed_url_loads_the_new_feed_details_and_entries() {
        let (app, _database, database) = test_app_with_db("feeds-update-url").await;
        let site = feed_site(true).await;
        let (status, body) = create_feed(&app, &format!("{site}/feed.xml"), 0).await;
        assert_eq!(status, StatusCode::CREATED);
        let id = body_json(&body)["id"].as_i64().expect("an id");

        let (status, body) = update_feed(
            &app,
            id,
            json!({ "url": format!("{site}/different-feed.xml") }),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
        let feed = body_json(&body);
        assert_eq!(feed["title"], "Other Feed");
        assert_eq!(feed["site_url"], format!("{site}/other"));
        assert_eq!(feed["description"], "Another test feed");

        let entries = database
            .stored_entries(id)
            .await
            .expect("the entries are readable");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].guid, "other-entry");
        assert_eq!(entries[0].title, Some("Other Entry".to_owned()));
    }

    #[tokio::test]
    async fn feeds_are_listed_by_category_and_position() {
        let (app, _database) = test_app("feeds-list").await;
        let site = feed_site(true).await;
        let categories = create_all(&app, &["News", "Tech"]).await;

        for (path, category) in [
            ("/news-1", categories[0]),
            ("/tech-1", categories[1]),
            ("/news-2", categories[0]),
        ] {
            let (status, body) = create_feed(&app, &format!("{site}{path}"), category).await;
            assert_eq!(
                status,
                StatusCode::CREATED,
                "{}",
                String::from_utf8_lossy(&body)
            );
        }

        let (status, body) = send(&app, get("/api/feeds")).await;
        assert_eq!(status, StatusCode::OK);
        let listed: Vec<(String, i64)> = body_json(&body)
            .as_array()
            .expect("a list of feeds")
            .iter()
            .map(|feed| {
                (
                    feed["url"].as_str().expect("a url").to_owned(),
                    feed["category_id"].as_i64().expect("a category id"),
                )
            })
            .collect();

        assert_eq!(
            listed,
            [
                (format!("{site}/news-1"), categories[0]),
                (format!("{site}/news-2"), categories[0]),
                (format!("{site}/tech-1"), categories[1]),
            ]
        );
    }

    #[tokio::test]
    async fn entries_are_listed_newest_first_and_can_be_filtered() {
        let (app, _database) = test_app("entries-list").await;
        let site = feed_site(true).await;
        let categories = create_all(&app, &["News", "Tech"]).await;

        let (_, body) = create_feed(&app, &format!("{site}/news.xml"), categories[0]).await;
        let news = body_json(&body);
        let (_, body) = create_feed(&app, &format!("{site}/tech.xml"), categories[1]).await;
        let tech = body_json(&body);

        let (status, body) = send(&app, get("/api/entries")).await;
        assert_eq!(status, StatusCode::OK);
        let page = body_json(&body);
        assert!(page["next_cursor"].is_null());
        let entries = page["entries"].as_array().expect("a list of entries");
        assert_eq!(entries.len(), 2);
        // Both entries share a publishing time, so the newest id comes first.
        assert_eq!(entries[0]["feed_id"], tech["id"]);
        assert_eq!(entries[1]["feed_id"], news["id"]);
        assert_eq!(entries[0]["title"], "First Entry");
        assert_eq!(entries[0]["published_at"], "2025-12-01T10:00:00Z");
        assert!(
            entries[0]["content"]
                .as_str()
                .is_some_and(|content| content.contains("<strong>world</strong>")),
            "{}",
            entries[0]["content"]
        );

        let (status, body) = send(
            &app,
            get(&format!(
                "/api/entries?feed_id={}",
                news["id"].as_i64().expect("an id")
            )),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let feed_page = body_json(&body);
        let feed_entries = feed_page["entries"].as_array().expect("a list of entries");
        assert_eq!(feed_entries.len(), 1);
        assert_eq!(feed_entries[0]["feed_id"], news["id"]);

        let (status, body) = send(
            &app,
            get(&format!("/api/entries?category_id={}", categories[1])),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let category_page = body_json(&body);
        let category_entries = category_page["entries"]
            .as_array()
            .expect("a list of entries");
        assert_eq!(category_entries.len(), 1);
        assert_eq!(category_entries[0]["feed_id"], tech["id"]);

        let (status, body) = send(
            &app,
            get(&format!(
                "/api/entries?feed_id={}&category_id={}",
                news["id"].as_i64().expect("an id"),
                categories[1]
            )),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert!(
            body_json(&body)["entries"]
                .as_array()
                .expect("a list of entries")
                .is_empty(),
            "both filters must match"
        );
    }

    #[tokio::test]
    async fn entries_are_bounded_by_a_limit() {
        let (app, _temporary, database) = test_app_with_db("entries-limit").await;
        let site = feed_site(true).await;
        let (_, body) = create_feed(&app, &format!("{site}/feed.xml"), 0).await;
        let feed_id = body_json(&body)["id"].as_i64().expect("an id");

        let extra: Vec<feed_fetch::EntryDetails> = (0..3)
            .map(|index| feed_fetch::EntryDetails {
                guid: format!("extra-{index}"),
                url: None,
                title: Some(format!("Extra {index}")),
                author: None,
                content: None,
                published_at: Some("2025-11-01T10:00:00Z".to_owned()),
            })
            .collect();
        database
            .save_entries(feed_id, &extra)
            .await
            .expect("the extra entries are stored");

        let (status, body) = send(&app, get("/api/entries?limit=2")).await;
        assert_eq!(status, StatusCode::OK);
        let page = body_json(&body);
        assert_eq!(
            page["entries"].as_array().expect("a list of entries").len(),
            2
        );
        assert!(page["next_cursor"].is_string(), "more entries remain");

        // A limit below one is raised to one instead of returning nothing.
        let (status, body) = send(&app, get("/api/entries?limit=0")).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body_json(&body)["entries"]
                .as_array()
                .expect("a list of entries")
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn entries_are_paginated_by_cursor() {
        let (app, _temporary, database) = test_app_with_db("entries-cursor").await;
        let site = feed_site(true).await;
        let (_, body) = create_feed(&app, &format!("{site}/feed.xml"), 0).await;
        let feed_id = body_json(&body)["id"].as_i64().expect("an id");

        // Two entries share a publishing time and two have no publishing time,
        // covering both parts of the cursor comparison.
        let extra: Vec<feed_fetch::EntryDetails> = [
            ("same-time", Some("2025-11-01T10:00:00Z")),
            ("dated", Some("2025-12-02T10:00:00Z")),
            ("undated-1", None),
            ("undated-2", None),
        ]
        .into_iter()
        .map(|(guid, published_at)| feed_fetch::EntryDetails {
            guid: guid.to_owned(),
            url: None,
            title: Some(guid.to_owned()),
            author: None,
            content: None,
            published_at: published_at.map(str::to_owned),
        })
        .collect();
        database
            .save_entries(feed_id, &extra)
            .await
            .expect("the extra entries are stored");

        let (status, body) = send(&app, get("/api/entries?limit=100")).await;
        assert_eq!(status, StatusCode::OK);
        let all: Vec<String> = body_json(&body)["entries"]
            .as_array()
            .expect("a list of entries")
            .iter()
            .map(|entry| entry["title"].as_str().expect("a title").to_owned())
            .collect();
        assert_eq!(
            all,
            [
                "dated",
                "First Entry",
                "same-time",
                "undated-2",
                "undated-1"
            ]
        );

        // Page through two at a time and collect every entry exactly once.
        let mut cursor: Option<String> = None;
        let mut titles = Vec::new();
        loop {
            let path = match &cursor {
                Some(cursor) => format!("/api/entries?limit=2&cursor={cursor}"),
                None => "/api/entries?limit=2".to_owned(),
            };
            let (status, body) = send(&app, get(&path)).await;
            assert_eq!(status, StatusCode::OK);
            let page = body_json(&body);
            titles.extend(
                page["entries"]
                    .as_array()
                    .expect("a list of entries")
                    .iter()
                    .map(|entry| entry["title"].as_str().expect("a title").to_owned()),
            );
            match page["next_cursor"].as_str() {
                Some(next) => cursor = Some(next.to_owned()),
                None => break,
            }
            assert!(titles.len() <= all.len(), "pagination must terminate");
        }
        assert_eq!(titles, all);
    }

    #[tokio::test]
    async fn entries_can_be_marked_as_favorites_and_filtered() {
        let (app, _database) = test_app("entries-favorite").await;
        let site = feed_site(true).await;
        create_feed(&app, &format!("{site}/feed.xml"), 0).await;

        let (status, body) = send(&app, get("/api/entries")).await;
        assert_eq!(status, StatusCode::OK);
        let page = body_json(&body);
        let entry = &page["entries"][0];
        assert_eq!(entry["favorite"], false);
        let id = entry["id"].as_i64().expect("an id");

        let (status, body) = send(
            &app,
            json_request(
                Method::PATCH,
                &format!("/api/entries/{id}"),
                json!({ "favorite": true }),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let updated = body_json(&body);
        assert_eq!(updated["id"], id);
        assert_eq!(updated["title"], "First Entry");
        assert_eq!(updated["favorite"], true);

        let (status, body) = send(&app, get("/api/entries?favorite=true")).await;
        assert_eq!(status, StatusCode::OK);
        let favorites = body_json(&body);
        let entries = favorites["entries"].as_array().expect("a list of entries");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0]["id"], id);

        let (status, body) = send(&app, get("/api/entries?favorite=false")).await;
        assert_eq!(status, StatusCode::OK);
        assert!(
            body_json(&body)["entries"]
                .as_array()
                .expect("a list of entries")
                .is_empty()
        );

        let (status, body) = send(
            &app,
            json_request(
                Method::PATCH,
                &format!("/api/entries/{id}"),
                json!({ "favorite": false }),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body_json(&body)["favorite"], false);

        let (status, body) = send(
            &app,
            json_request(
                Method::PATCH,
                "/api/entries/999",
                json!({ "favorite": true }),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body_json(&body)["error"], "entry not found");
    }

    #[tokio::test]
    async fn entries_can_be_marked_as_read() {
        let (app, _database) = test_app("entries-read").await;
        let site = feed_site(true).await;
        create_feed(&app, &format!("{site}/feed.xml"), 0).await;

        let (status, body) = send(&app, get("/api/entries")).await;
        assert_eq!(status, StatusCode::OK);
        let page = body_json(&body);
        let entry = &page["entries"][0];
        assert!(entry["read_at"].is_null());
        let id = entry["id"].as_i64().expect("an id");

        let (status, body) = send(
            &app,
            json_request(
                Method::PATCH,
                &format!("/api/entries/{id}"),
                json!({ "read": true }),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let updated = body_json(&body);
        assert_eq!(updated["id"], id);
        assert_eq!(updated["favorite"], false);
        let read_at = updated["read_at"]
            .as_str()
            .expect("a read timestamp")
            .to_owned();
        assert!(read_at.ends_with('Z'), "{read_at}");

        let (status, body) = send(&app, get("/api/entries")).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body_json(&body)["entries"][0]["read_at"], read_at);

        let (status, body) = send(&app, get("/api/entries?read=true")).await;
        assert_eq!(status, StatusCode::OK);
        let read_entries = body_json(&body);
        let read_entries = read_entries["entries"]
            .as_array()
            .expect("a list of entries");
        assert_eq!(read_entries.len(), 1);
        assert_eq!(read_entries[0]["id"], id);

        let (status, body) = send(&app, get("/api/entries?read=false")).await;
        assert_eq!(status, StatusCode::OK);
        assert!(
            body_json(&body)["entries"]
                .as_array()
                .expect("a list of entries")
                .is_empty()
        );

        // Marking it as a favorite leaves the read state intact.
        let (status, body) = send(
            &app,
            json_request(
                Method::PATCH,
                &format!("/api/entries/{id}"),
                json!({ "favorite": true }),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let updated = body_json(&body);
        assert_eq!(updated["favorite"], true);
        assert_eq!(updated["read_at"], read_at);

        let (status, body) = send(
            &app,
            json_request(
                Method::PATCH,
                &format!("/api/entries/{id}"),
                json!({ "read": false }),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let updated = body_json(&body);
        assert!(updated["read_at"].is_null());
        assert_eq!(updated["favorite"], true);

        let (status, body) = send(&app, get("/api/entries?read=true")).await;
        assert_eq!(status, StatusCode::OK);
        assert!(
            body_json(&body)["entries"]
                .as_array()
                .expect("a list of entries")
                .is_empty()
        );

        let (status, body) = send(&app, get("/api/entries?read=false")).await;
        assert_eq!(status, StatusCode::OK);
        let unread_entries = body_json(&body);
        let unread_entries = unread_entries["entries"]
            .as_array()
            .expect("a list of entries");
        assert_eq!(unread_entries.len(), 1);
        assert_eq!(unread_entries[0]["id"], id);
    }

    #[tokio::test]
    async fn invalid_entry_queries_are_json_errors() {
        let (app, _database) = test_app("entries-invalid").await;

        let (status, body) = send(&app, get("/api/entries?feed_id=abc")).await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(
            body_json(&body)["error"],
            "feed_id and category_id must be numbers and favorite and read booleans"
        );

        let (status, _) = send(&app, get("/api/entries?favorite=maybe")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);

        let (status, body) = send(&app, get("/api/entries?cursor=not-a-cursor")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body_json(&body)["error"], "cursor is not valid");
    }

    #[tokio::test]
    async fn feeds_without_a_favicon_are_still_created() {
        let (app, _database) = test_app("feeds-no-favicon").await;
        let site = feed_site(false).await;

        let (status, body) = create_feed(&app, &format!("{site}/feed-no-favicon.xml"), 0).await;

        assert_eq!(
            status,
            StatusCode::CREATED,
            "{}",
            String::from_utf8_lossy(&body)
        );
        let feed = body_json(&body);
        assert_eq!(feed["site_url"], format!("{site}/no-favicon"));
        assert!(feed["favicon"].is_null());
        assert!(feed["favicon_mime_type"].is_null());
    }

    #[tokio::test]
    async fn an_unfetchable_icon_falls_back_to_the_site_favicon() {
        let (app, _database) = test_app("feeds-data-icon").await;
        let site = feed_site(true).await;

        let (status, body) = create_feed(&app, &format!("{site}/feed-data-icon.xml"), 0).await;

        assert_eq!(
            status,
            StatusCode::CREATED,
            "{}",
            String::from_utf8_lossy(&body)
        );
        let feed = body_json(&body);
        assert_png_favicon(&feed);
    }

    #[tokio::test]
    async fn a_broken_declared_icon_falls_back_to_the_site_favicon() {
        let (app, _database) = test_app("feeds-broken-icon").await;
        let site = feed_site(true).await;

        let (status, body) = create_feed(&app, &format!("{site}/feed-broken-icon.xml"), 0).await;

        assert_eq!(
            status,
            StatusCode::CREATED,
            "{}",
            String::from_utf8_lossy(&body)
        );
        let feed = body_json(&body);
        assert_png_favicon(&feed);
    }

    #[tokio::test]
    async fn an_unreadable_favicon_is_stored_as_null() {
        let (app, _database) = test_app("feeds-invalid-icon").await;
        let site = feed_site(false).await;

        let (status, body) = create_feed(&app, &format!("{site}/feed-invalid-icon.xml"), 0).await;

        assert_eq!(
            status,
            StatusCode::CREATED,
            "{}",
            String::from_utf8_lossy(&body)
        );
        let feed = body_json(&body);
        assert!(feed["favicon"].is_null());
        assert!(feed["favicon_mime_type"].is_null());
    }

    #[tokio::test]
    async fn an_unsupported_declared_icon_falls_back_to_the_next_one() {
        let (app, _database) = test_app("feeds-svg-icon").await;
        let site = feed_site(false).await;

        let (status, body) = create_feed(&app, &format!("{site}/feed-svg-icon.xml"), 0).await;

        assert_eq!(
            status,
            StatusCode::CREATED,
            "{}",
            String::from_utf8_lossy(&body)
        );
        let feed = body_json(&body);
        assert_png_favicon(&feed);
    }

    #[tokio::test]
    async fn a_large_site_page_still_declares_its_favicon() {
        let (app, _database) = test_app("feeds-large-page").await;
        let site = feed_site(false).await;

        let (status, body) = create_feed(&app, &format!("{site}/feed-large-page.xml"), 0).await;

        assert_eq!(
            status,
            StatusCode::CREATED,
            "{}",
            String::from_utf8_lossy(&body)
        );
        let feed = body_json(&body);
        assert_png_favicon(&feed);
    }

    #[tokio::test]
    async fn a_redirected_feed_is_followed() {
        let (app, _database) = test_app("feeds-redirect").await;
        let site = feed_site(true).await;
        let url = format!("{site}/redirect");

        let (status, body) = create_feed(&app, &url, 0).await;

        assert_eq!(
            status,
            StatusCode::CREATED,
            "{}",
            String::from_utf8_lossy(&body)
        );
        let feed = body_json(&body);
        assert_eq!(feed["url"], url);
        assert_eq!(feed["title"], "Example Feed");
    }

    #[tokio::test]
    async fn oversized_feeds_are_rejected() {
        let (app, _database) = test_app("feeds-too-large").await;
        let site = feed_site(true).await;

        for path in ["/huge-feed", "/streamed-huge-feed"] {
            let (status, body) = create_feed(&app, &format!("{site}{path}"), 0).await;

            assert_eq!(status, StatusCode::BAD_REQUEST, "{path}");
            assert_eq!(
                body_json(&body)["error"],
                "feed is larger than 10 MB",
                "{path}"
            );
        }
    }

    #[tokio::test]
    async fn invalid_feed_requests_are_rejected() {
        let (app, _database) = test_app("feeds-invalid").await;
        let site = feed_site(true).await;
        let url = format!("{site}/feed.xml");

        let (status, _) = create_feed(&app, "   ", 0).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);

        let (status, body) = create_feed(&app, &url, 999).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body_json(&body)["error"], "category not found");

        let (status, _) = create_feed(&app, &url, 0).await;
        assert_eq!(status, StatusCode::CREATED);

        let (status, body) = create_feed(&app, &url, 0).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(
            body_json(&body)["error"],
            "a feed with that URL already exists"
        );

        let (status, body) = create_feed(&app, &format!("{site}/not-a-feed"), 0).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(
            body_json(&body)["error"]
                .as_str()
                .is_some_and(|error| error.starts_with("could not parse feed")),
            "{}",
            String::from_utf8_lossy(&body)
        );

        let (status, body) = create_feed(&app, &format!("{site}/missing-feed"), 0).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(
            body_json(&body)["error"]
                .as_str()
                .is_some_and(|error| error.starts_with("could not fetch feed")),
            "{}",
            String::from_utf8_lossy(&body)
        );

        let (status, body) = create_feed(&app, "http://127.0.0.1:1/feed.xml", 0).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(
            body_json(&body)["error"]
                .as_str()
                .is_some_and(|error| error.starts_with("could not fetch feed")),
            "{}",
            String::from_utf8_lossy(&body)
        );
    }

    #[tokio::test]
    async fn a_feed_can_be_edited_field_by_field() {
        let (app, _database) = test_app("feeds-update").await;
        let site = feed_site(true).await;
        let (status, _) = create_feed(&app, &format!("{site}/feed.xml"), 0).await;
        assert_eq!(status, StatusCode::CREATED);

        let (status, body) = update_feed(
            &app,
            1,
            json!({
                "url": format!("{site}/atom.xml"),
                "title": "Example",
                "site_url": "https://example.com",
                "description": "A custom description",
                "refresh_interval": 30,
                "user_agent": "Rust Reader",
                "favicon": "aWNvbg==",
                "favicon_mime_type": "image/png"
            }),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
        let feed = body_json(&body);
        assert_eq!(feed["url"], format!("{site}/atom.xml"));
        assert_eq!(feed["title"], "Example");
        assert_eq!(feed["site_url"], "https://example.com");
        assert_eq!(feed["description"], "A custom description");
        assert_eq!(feed["refresh_interval"], 30);
        assert_eq!(feed["user_agent"], "Rust Reader");
        assert_eq!(feed["favicon"], "aWNvbg==");
        assert_eq!(feed["favicon_mime_type"], "image/png");
        assert_eq!(feed["category_id"], 0);
        assert_eq!(feed["position"], 1.0);

        let (status, body) = update_feed(&app, 1, json!({ "title": "Renamed" })).await;
        assert_eq!(status, StatusCode::OK);
        let feed = body_json(&body);
        assert_eq!(feed["title"], "Renamed");
        assert_eq!(feed["user_agent"], "Rust Reader");

        let (status, body) = update_feed(
            &app,
            1,
            json!({
                "title": null,
                "site_url": null,
                "description": null,
                "refresh_interval": null,
                "user_agent": null,
                "favicon": null,
                "favicon_mime_type": null
            }),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let feed = body_json(&body);
        assert!(feed["title"].is_null());
        assert!(feed["site_url"].is_null());
        assert!(feed["description"].is_null());
        assert!(feed["refresh_interval"].is_null());
        assert!(feed["user_agent"].is_null());
        assert!(feed["favicon"].is_null());
        assert!(feed["favicon_mime_type"].is_null());
    }

    #[tokio::test]
    async fn editing_a_feed_without_changing_its_url_skips_fetch() {
        let (app, _temporary, database) = test_app_with_db("feeds-update-same-url").await;
        let feed = database
            .create_feed(
                "http://127.0.0.1:1/unreachable.xml",
                0,
                &feed_fetch::FeedDetails::default(),
            )
            .await
            .expect("the feed is inserted");

        let (status, body) = update_feed(
            &app,
            feed.id,
            json!({ "url": feed.url, "title": "Renamed" }),
        )
        .await;

        assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
        assert_eq!(body_json(&body)["title"], "Renamed");
    }

    #[tokio::test]
    async fn feeds_move_within_their_category() {
        let (app, _database) = test_app("feeds-position").await;
        let site = feed_site(true).await;
        for path in ["/1", "/2", "/3"] {
            let (status, _) = create_feed(&app, &format!("{site}{path}"), 0).await;
            assert_eq!(status, StatusCode::CREATED);
        }

        let (status, body) = update_feed(&app, 3, json!({ "index": 0 })).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body_json(&body)["position"], 0.0);

        let (status, body) = update_feed(&app, 2, json!({ "index": 1 })).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body_json(&body)["position"], 0.5);
    }

    #[tokio::test]
    async fn moving_a_feed_to_another_category_appends_it() {
        let (app, _database) = test_app("feeds-category").await;
        let site = feed_site(true).await;
        let categories = create_all(&app, &["News", "Tech"]).await;
        create_feed(&app, &format!("{site}/news"), categories[0]).await;
        create_feed(&app, &format!("{site}/tech-1"), categories[1]).await;
        create_feed(&app, &format!("{site}/tech-2"), categories[1]).await;

        let (status, body) = update_feed(&app, 1, json!({ "category_id": categories[1] })).await;

        assert_eq!(status, StatusCode::OK);
        let feed = body_json(&body);
        assert_eq!(feed["category_id"], categories[1]);
        assert_eq!(feed["position"], 3.0);
    }

    #[tokio::test]
    async fn invalid_feed_updates_are_rejected() {
        let (app, _database) = test_app("feeds-update-invalid").await;
        let site = feed_site(true).await;
        let url = format!("{site}/feed.xml");
        create_feed(&app, &url, 0).await;
        create_feed(&app, &format!("{site}/other.xml"), 0).await;

        let (status, _) = update_feed(&app, 1, json!({ "url": "   " })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);

        let (status, body) = update_feed(&app, 1, json!({ "category_id": 999 })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body_json(&body)["error"], "category not found");

        let (status, body) = update_feed(
            &app,
            1,
            json!({
                "url": "http://127.0.0.1:1/unreachable.xml",
                "category_id": 999
            }),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body_json(&body)["error"], "category not found");

        for interval in [0, -5] {
            let (status, body) =
                update_feed(&app, 1, json!({ "refresh_interval": interval })).await;
            assert_eq!(status, StatusCode::BAD_REQUEST);
            assert_eq!(
                body_json(&body)["error"],
                "refresh interval must be at least 1 minute"
            );
        }

        let (status, body) = update_feed(&app, 2, json!({ "url": url })).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(
            body_json(&body)["error"],
            "a feed with that URL already exists"
        );

        let (status, _) = update_feed(&app, 999, json!({ "title": "Missing" })).await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        let (status, body) =
            update_feed(&app, 1, json!({ "url": format!("{site}/not-a-feed") })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(
            body_json(&body)["error"]
                .as_str()
                .is_some_and(|error| error.starts_with("could not parse feed")),
            "{}",
            String::from_utf8_lossy(&body)
        );
        assert_eq!(list_feeds(&app).await[0]["url"], url);

        let (status, body) =
            update_feed(&app, 1, json!({ "url": format!("{site}/missing-feed") })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(
            body_json(&body)["error"]
                .as_str()
                .is_some_and(|error| error.starts_with("could not fetch feed")),
            "{}",
            String::from_utf8_lossy(&body)
        );
        assert_eq!(list_feeds(&app).await[0]["url"], url);
    }

    #[tokio::test]
    async fn moving_categories_repeatedly_keeps_the_order() {
        let (app, _database) = test_app("categories-rebalance").await;
        create_all(&app, &["News", "Tech", "Design", "Life"]).await;

        // Each move halves the gap before the second position, so after enough
        // moves the midpoint no longer fits and the list is renumbered.
        for _ in 0..80 {
            let middle = list_categories(&app).await[3]["id"]
                .as_i64()
                .expect("an id");
            let (status, _) = send(
                &app,
                json_request(
                    Method::PATCH,
                    &format!("/api/categories/{middle}"),
                    json!({ "index": 2 }),
                ),
            )
            .await;
            assert_eq!(status, StatusCode::OK);
        }

        let categories = list_categories(&app).await;
        let positions: Vec<f64> = categories
            .iter()
            .map(|category| category["position"].as_f64().expect("a position"))
            .collect();
        assert_eq!(positions.len(), 5);
        assert!(
            positions.windows(2).all(|pair| pair[0] < pair[1]),
            "{positions:?}"
        );
    }

    #[tokio::test]
    async fn importing_opml_creates_feeds_from_the_fetched_feed() {
        let (app, _database) = test_app("opml-import").await;
        let site = feed_site(true).await;
        let first = format!("{site}/feed.xml");
        let second = format!("{site}/different-feed.xml");
        let ignored = format!("{site}/ignored.xml");
        let opml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
            <opml version="2.0">
              <head><title>Reader</title></head>
              <body>
                <outline text="News">
                  <outline type="rss" text="Wrong Title" title="Wrong Title"
                           htmlUrl="https://wrong.example" xmlUrl="{first}">
                    <outline xmlUrl="{ignored}"/>
                  </outline>
                </outline>
                <outline type="rss" text="Other" xmlUrl="{second}"/>
              </body>
            </opml>"#
        );

        let (status, body) = import_opml(&app, opml).await;

        assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
        let result = body_json(&body);
        let imported = result["imported"].as_array().expect("the imported feeds");
        assert_eq!(imported.len(), 2);
        assert_eq!(imported[0]["url"], first);
        assert_eq!(imported[0]["title"], "Example Feed");
        assert_eq!(imported[0]["site_url"], format!("{site}/"));
        assert_eq!(imported[0]["description"], "A test feed");
        assert_eq!(imported[0]["favicon_mime_type"], "image/png");
        let created = result["created_categories"]
            .as_array()
            .expect("the created categories");
        assert_eq!(created.len(), 1);
        assert_eq!(created[0]["name"], "News");
        assert_eq!(imported[0]["category_id"], created[0]["id"]);
        assert_eq!(imported[1]["url"], second);
        assert_eq!(imported[1]["title"], "Other Feed");
        assert_eq!(imported[1]["site_url"], format!("{site}/other"));
        assert_eq!(imported[1]["category_id"], 0);
        assert!(result["skipped"].as_array().expect("skipped").is_empty());
        assert!(result["failed"].as_array().expect("failed").is_empty());

        let feed_id = imported[0]["id"].as_i64().expect("an id");
        let (status, body) = send(&app, get(&format!("/api/entries?feed_id={feed_id}"))).await;
        assert_eq!(status, StatusCode::OK);
        let entries = body_json(&body);
        assert_eq!(entries["entries"][0]["title"], "First Entry");
    }

    #[tokio::test]
    async fn importing_opml_maps_folder_outlines_to_categories() {
        let (app, _database) = test_app("opml-folders").await;
        let site = feed_site(true).await;
        let news = create(&app, "News").await["id"].as_i64().expect("an id");
        let opml = format!(
            r#"<opml version="2.0"><body>
              <outline text="News">
                <outline xmlUrl="{site}/news.xml"/>
              </outline>
              <outline text="Tech">
                <outline text="Rust">
                  <outline xmlUrl="{site}/nested.xml"/>
                </outline>
                <outline xmlUrl="{site}/tech.xml"/>
              </outline>
              <outline text="news">
                <outline xmlUrl="{site}/lower.xml"/>
              </outline>
              <outline text="Feed With Child" xmlUrl="{site}/root.xml">
                <outline xmlUrl="{site}/ignored.xml"/>
              </outline>
              <outline text="" title="Design">
                <outline xmlUrl="{site}/design.xml"/>
              </outline>
            </body></opml>"#
        );

        let (status, body) = import_opml(&app, opml).await;

        assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
        let result = body_json(&body);
        let imported = result["imported"].as_array().expect("the imported feeds");
        assert_eq!(imported.len(), 6);
        let category_of = |path: &str| -> i64 {
            let url = format!("{site}{path}");
            imported
                .iter()
                .find(|feed| feed["url"] == url)
                .unwrap_or_else(|| panic!("missing feed {path}"))["category_id"]
                .as_i64()
                .expect("a category id")
        };
        assert_eq!(category_of("/news.xml"), news);
        let created = result["created_categories"]
            .as_array()
            .expect("the created categories");
        let created_names: Vec<&str> = created
            .iter()
            .map(|category| category["name"].as_str().expect("a name"))
            .collect();
        assert_eq!(created_names, ["Tech", "news", "Design"]);
        let created_id = |name: &str| -> i64 {
            created
                .iter()
                .find(|category| category["name"] == name)
                .unwrap_or_else(|| panic!("missing category {name}"))["id"]
                .as_i64()
                .expect("an id")
        };
        assert_eq!(category_of("/nested.xml"), created_id("Tech"));
        assert_eq!(category_of("/tech.xml"), created_id("Tech"));
        assert_eq!(category_of("/lower.xml"), created_id("news"));
        assert_eq!(category_of("/design.xml"), created_id("Design"));
        assert_eq!(category_of("/root.xml"), 0);
        assert!(
            imported
                .iter()
                .all(|feed| feed["url"] != format!("{site}/ignored.xml")),
            "children of a feed outline are ignored"
        );
        assert_eq!(
            names(&app).await,
            ["Uncategorized", "News", "Tech", "news", "Design"]
        );
        assert!(result["skipped"].as_array().expect("skipped").is_empty());
        assert!(result["failed"].as_array().expect("failed").is_empty());
    }

    #[tokio::test]
    async fn importing_opml_puts_unnamed_folders_and_root_feeds_in_uncategorized() {
        let (app, _database) = test_app("opml-unnamed").await;
        let site = feed_site(true).await;
        let opml = format!(
            r#"<opml version="2.0"><body>
              <outline text="   ">
                <outline text="Nested">
                  <outline xmlUrl="{site}/nested.xml"/>
                </outline>
              </outline>
              <outline text="">
                <outline xmlUrl="{site}/empty.xml"/>
              </outline>
              <outline xmlUrl="{site}/root.xml"/>
            </body></opml>"#
        );

        let (status, body) = import_opml(&app, opml).await;

        assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
        let result = body_json(&body);
        let imported = result["imported"].as_array().expect("the imported feeds");
        assert_eq!(imported.len(), 3);
        assert!(
            imported.iter().all(|feed| feed["category_id"] == 0),
            "unnamed folders and root feeds use Uncategorized"
        );
        assert!(
            result["created_categories"]
                .as_array()
                .expect("the created categories")
                .is_empty()
        );
        assert_eq!(names(&app).await, ["Uncategorized"]);
    }

    #[tokio::test]
    async fn importing_opml_skips_existing_and_duplicate_urls() {
        let (app, _database) = test_app("opml-duplicates").await;
        let site = feed_site(true).await;
        let existing = format!("{site}/existing.xml");
        let fresh = format!("{site}/fresh.xml");
        let news = create(&app, "News").await;
        let news_id = news["id"].as_i64().expect("an id");
        let (status, body) = create_feed(&app, &existing, news_id).await;
        assert_eq!(status, StatusCode::CREATED);
        let existing_id = body_json(&body)["id"].as_i64().expect("an id");
        let (status, _) = update_feed(&app, existing_id, json!({ "title": "Mine" })).await;
        assert_eq!(status, StatusCode::OK);

        let opml = format!(
            r#"<opml version="2.0"><body>
              <outline xmlUrl="{existing}"/>
              <outline xmlUrl="{fresh}"/>
              <outline xmlUrl="{fresh}"/>
              <outline xmlUrl="{existing}"/>
            </body></opml>"#
        );
        let (status, body) = import_opml(&app, opml).await;

        assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
        let result = body_json(&body);
        let imported = result["imported"].as_array().expect("the imported feeds");
        assert_eq!(imported.len(), 1);
        assert_eq!(imported[0]["url"], fresh);
        assert_eq!(
            result["skipped"],
            json!([existing, fresh, existing]),
            "existing URLs and later duplicates are skipped"
        );
        assert!(result["failed"].as_array().expect("failed").is_empty());

        let feeds = list_feeds(&app).await;
        assert_eq!(feeds.len(), 2);
        let existing_feed = feeds
            .iter()
            .find(|feed| feed["url"] == existing)
            .expect("the existing feed");
        assert_eq!(existing_feed["title"], "Mine");
        assert_eq!(existing_feed["category_id"], news_id);
        let fresh_feed = feeds
            .iter()
            .find(|feed| feed["url"] == fresh)
            .expect("the imported feed");
        assert_eq!(fresh_feed["category_id"], 0);
    }

    #[tokio::test]
    async fn importing_opml_reports_bad_feeds_and_imports_the_rest() {
        let (app, _database) = test_app("opml-partial").await;
        let site = feed_site(true).await;
        let good = format!("{site}/good.xml");
        let not_feed = format!("{site}/not-a-feed");
        let missing = format!("{site}/missing-feed");
        let unreachable = "http://127.0.0.1:1/unreachable.xml";
        let opml = format!(
            r#"<opml version="1.0"><body>
              <outline xmlUrl="{good}"/>
              <outline xmlUrl=""/>
              <outline xmlUrl="/relative.xml"/>
              <outline xmlUrl="ftp://example.com/feed.xml"/>
              <outline xmlUrl="{not_feed}"/>
              <outline xmlUrl="{missing}"/>
              <outline xmlUrl="{unreachable}"/>
            </body></opml>"#
        );

        let (status, body) = import_opml(&app, opml).await;

        assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
        let result = body_json(&body);
        let imported = result["imported"].as_array().expect("the imported feeds");
        assert_eq!(imported.len(), 1);
        assert_eq!(imported[0]["url"], good);
        assert!(result["skipped"].as_array().expect("skipped").is_empty());

        let failed = result["failed"].as_array().expect("the failures");
        assert_eq!(failed.len(), 6);
        let failed_urls: Vec<&str> = failed
            .iter()
            .map(|failure| failure["url"].as_str().expect("a URL"))
            .collect();
        assert_eq!(
            failed_urls,
            [
                "",
                "/relative.xml",
                "ftp://example.com/feed.xml",
                not_feed.as_str(),
                missing.as_str(),
                unreachable,
            ]
        );
        assert_eq!(failed[0]["reason"], "feed URL must not be empty");
        assert_eq!(
            failed[1]["reason"],
            "feed URL must be an absolute http(s) URL"
        );
        assert_eq!(failed[2]["reason"], "feed URL must use http or https");
        assert!(
            failed[3]["reason"]
                .as_str()
                .is_some_and(|reason| reason.starts_with("could not parse feed")),
            "{}",
            failed[3]["reason"]
        );
        assert!(
            failed[4]["reason"]
                .as_str()
                .is_some_and(|reason| reason.starts_with("could not fetch feed")),
            "{}",
            failed[4]["reason"]
        );
        assert!(
            failed[5]["reason"]
                .as_str()
                .is_some_and(|reason| reason.starts_with("could not fetch feed")),
            "{}",
            failed[5]["reason"]
        );
        assert_eq!(list_feeds(&app).await.len(), 1);
    }

    #[tokio::test]
    async fn importing_invalid_opml_files_is_rejected() {
        let (app, _database) = test_app("opml-invalid").await;
        let cases = [
            ("<opml><body>", "malformed OPML XML"),
            (
                r#"<rss version="2.0"><channel/></rss>"#,
                "OPML root element must be <opml>",
            ),
            (
                r#"<opml version="2.0"><head/></opml>"#,
                "OPML is missing <body>",
            ),
            (
                r#"<opml version="2.0"><body><outline text="Folder"/></body></opml>"#,
                "OPML contains no feeds",
            ),
        ];

        for (xml, message) in cases {
            let (status, body) = import_opml(&app, xml).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{xml}");
            assert_eq!(body_json(&body)["error"], message, "{xml}");
        }

        let large = format!(
            "<opml><body>{}</body></opml>",
            " ".repeat(crate::opml::OPML_LIMIT)
        );
        let (status, body) = import_opml(&app, large).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body_json(&body)["error"], "OPML file is larger than 1 MB");

        let outlines = (0..=500)
            .map(|index| format!(r#"<outline xmlUrl="https://example.com/{index}.xml"/>"#))
            .collect::<String>();
        let too_many = format!(r#"<opml version="2.0"><body>{outlines}</body></opml>"#);
        let (status, body) = import_opml(&app, too_many).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(
            body_json(&body)["error"],
            "OPML contains more than 500 feeds"
        );
    }

    #[tokio::test]
    async fn importing_opml_accepts_files_at_the_limits() {
        let (app, _database) = test_app("opml-limits").await;

        // 500 feed outlines sharing one invalid URL pass the cap without fetching.
        let outlines = (0..500)
            .map(|_| r#"<outline xmlUrl="/relative.xml"/>"#)
            .collect::<String>();
        let max_feeds = format!(r#"<opml version="2.0"><body>{outlines}</body></opml>"#);
        let (status, body) = import_opml(&app, max_feeds).await;
        assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
        let result = body_json(&body);
        assert_eq!(result["failed"].as_array().expect("failed").len(), 1);
        assert_eq!(result["skipped"].as_array().expect("skipped").len(), 499);

        let start = r#"<opml version="2.0"><body><outline xmlUrl=""/>"#;
        let end = "</body></opml>";
        let padding = crate::opml::OPML_LIMIT - start.len() - end.len();
        let exact = format!("{start}{}{end}", " ".repeat(padding));
        assert_eq!(exact.len(), crate::opml::OPML_LIMIT);
        let (status, body) = import_opml(&app, exact).await;
        assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
        let result = body_json(&body);
        assert_eq!(result["failed"].as_array().expect("failed").len(), 1);
    }
}
