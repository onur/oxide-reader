//! Serving the compiled React frontend from the API binary.
//!
//! Release builds (`debug_assertions` off) bake `ui/dist` into the executable
//! with `rust-embed`, so the artifact we ship is one self-contained file. Debug
//! builds skip the embed entirely: they must compile in a checkout that never
//! ran a UI build, and the development loop serves the UI from Vite with
//! `pnpm dev:ui`.

use axum::{
    http::{Method, Uri},
    response::Response,
};

#[cfg(not(debug_assertions))]
use axum::http::{HeaderValue, header};

use crate::error::{Error, Result};

#[cfg(not(debug_assertions))]
use axum::body::Body;

/// Everything at or below this prefix is API traffic and must never resolve to the SPA shell.
const API_PREFIX: &str = "/api/";

/// Vite emits content-hashed file names under `assets/`, so they may be cached forever.
#[cfg(any(not(debug_assertions), test))]
const IMMUTABLE: &str = "public, max-age=31536000, immutable";

/// Feed contents are sanitized and entry images may come from any feed site, so
/// images are allowed broadly while scripts, styles and connections stay local.
/// The inline theme bootstrap in `ui/index.html` is allowed by its SHA-256 hash;
/// update the hash here if that script changes.
#[cfg(any(not(debug_assertions), test))]
const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; \
    script-src 'self' 'sha256-vdkUxkbvCHxV7CeBR6IC4fBDQ8KYk6nfy56VpZNzuEI='; \
    style-src 'self'; img-src 'self' data: http: https:; font-src 'self'; \
    connect-src 'self'; worker-src 'self'; object-src 'none'; base-uri 'self'; \
    form-action 'self'; frame-ancestors 'none'";

/// The security policy applies only to the HTML shell, not assets or the API.
#[cfg(any(not(debug_assertions), test))]
fn content_security_policy(asset: &str) -> Option<&'static str> {
    (asset == "index.html").then_some(CONTENT_SECURITY_POLICY)
}

/// Fallback handler for every request no explicit route matched.
pub(crate) async fn serve(method: Method, uri: Uri) -> Result<Response> {
    let path = uri.path();

    // An unknown `/api/...` route is a missing endpoint, not a client-side route.
    if path == "/api" || path.starts_with(API_PREFIX) {
        return Err(Error::NotFound("not found"));
    }
    if method != Method::GET && method != Method::HEAD {
        return Err(Error::MethodNotAllowed);
    }

    #[cfg(not(debug_assertions))]
    if let Some((asset, bytes)) = lookup(path) {
        return Ok(asset_response(&asset, bytes));
    }

    #[cfg(not(debug_assertions))]
    let hint = "not found";

    #[cfg(debug_assertions)]
    let hint = "this is a debug build and serves no UI: run `pnpm dev:ui` for the Vite dev server, \
                or `pnpm build` for a release binary with the UI embedded";

    Err(Error::NotFound(hint))
}

/// Resolves a request path to the embedded asset that should answer it.
///
/// Exact matches win; a path without a file extension is a client-side route and
/// falls back to `index.html` so the router can handle it in the browser.
#[cfg(not(debug_assertions))]
fn lookup(request_path: &str) -> Option<(String, Vec<u8>)> {
    let requested = request_path.trim_start_matches('/');
    if let Some(file) = assets::Ui::get(requested) {
        return Some((requested.to_owned(), file.data.into_owned()));
    }
    if !wants_spa_shell(requested) {
        return None;
    }
    let shell = assets::Ui::get("index.html")?;
    Some(("index.html".to_owned(), shell.data.into_owned()))
}

#[cfg(not(debug_assertions))]
mod assets {
    use rust_embed::Embed;

    #[derive(Embed)]
    #[folder = "../ui/dist/"]
    pub(super) struct Ui;
}

/// A path whose last segment has no extension is a client-side route.
#[cfg(any(not(debug_assertions), test))]
fn wants_spa_shell(requested: &str) -> bool {
    requested
        .rsplit('/')
        .next()
        .is_some_and(|segment| !segment.contains('.'))
}

/// Hashed bundles never change; the shell and other files must be revalidated.
#[cfg(any(not(debug_assertions), test))]
fn cache_control(asset: &str) -> &'static str {
    if asset.starts_with("assets/") {
        IMMUTABLE
    } else {
        "no-cache"
    }
}

#[cfg(not(debug_assertions))]
fn content_type(asset: &str) -> HeaderValue {
    let mime = mime_guess::from_path(asset).first_or_octet_stream();
    HeaderValue::from_str(mime.as_ref())
        .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream"))
}

#[cfg(not(debug_assertions))]
fn asset_response(asset: &str, bytes: Vec<u8>) -> Response {
    let mut response = Response::new(Body::from(bytes));
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, content_type(asset));
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(cache_control(asset)),
    );
    if let Some(policy) = content_security_policy(asset) {
        headers.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(policy),
        );
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        Router,
        body::Body,
        http::{Request, StatusCode, header},
        routing::get,
    };
    #[cfg(not(debug_assertions))]
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    fn app() -> Router {
        Router::new()
            .route("/api/health", get(|| async { "ok" }))
            .fallback(serve)
    }

    async fn call(request: Request<Body>) -> Response {
        app().oneshot(request).await.expect("router is infallible")
    }

    async fn get_uri(uri: &str) -> Response {
        call(
            Request::builder()
                .uri(uri)
                .body(Body::empty())
                .expect("valid request"),
        )
        .await
    }

    #[tokio::test]
    async fn unknown_api_paths_are_json_404s_not_the_spa() {
        for uri in ["/api", "/api/nope", "/api/health/extra"] {
            let response = get_uri(uri).await;
            assert_eq!(response.status(), StatusCode::NOT_FOUND, "{uri}");
            assert_eq!(
                response.headers().get(header::CONTENT_TYPE).unwrap(),
                "application/json",
                "{uri}"
            );
            assert_eq!(response.headers().get(header::CACHE_CONTROL), None, "{uri}");
        }
    }

    #[tokio::test]
    async fn api_routes_still_answer() {
        let response = get_uri("/api/health").await;
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn the_fallback_only_answers_reads() {
        let request = Request::builder()
            .method("POST")
            .uri("/about")
            .body(Body::empty())
            .expect("valid request");
        let response = call(request).await;
        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
        assert_eq!(
            response.headers().get(header::CONTENT_TYPE).unwrap(),
            "application/json"
        );
    }

    #[test]
    fn extensionless_paths_are_client_side_routes() {
        assert!(wants_spa_shell(""));
        assert!(wants_spa_shell("about"));
        assert!(wants_spa_shell("settings/profile"));
        assert!(!wants_spa_shell("assets/index-abc123.js"));
        assert!(!wants_spa_shell("favicon.ico"));
    }

    #[test]
    fn hashed_assets_are_cached_immutably_and_a_shell_is_not() {
        assert_eq!(cache_control("assets/index-abc123.js"), IMMUTABLE);
        assert_eq!(cache_control("index.html"), "no-cache");
        for asset in [
            "manifest.webmanifest",
            "sw.js",
            "registerSW.js",
            "icon-192.png",
            "icon-512.png",
            "icon-maskable-512.png",
            "apple-touch-icon.png",
        ] {
            assert_eq!(cache_control(asset), "no-cache", "{asset}");
        }
    }

    #[test]
    fn the_shell_policy_restricts_scripts_object_and_framing() {
        assert!(CONTENT_SECURITY_POLICY.contains("default-src 'self'"));
        assert!(
            CONTENT_SECURITY_POLICY.contains(
                "script-src 'self' 'sha256-vdkUxkbvCHxV7CeBR6IC4fBDQ8KYk6nfy56VpZNzuEI='"
            )
        );
        assert!(CONTENT_SECURITY_POLICY.contains("object-src 'none'"));
        assert!(CONTENT_SECURITY_POLICY.contains("base-uri 'self'"));
        assert!(CONTENT_SECURITY_POLICY.contains("frame-ancestors 'none'"));
        assert!(!CONTENT_SECURITY_POLICY.contains("unsafe-inline"));
        assert!(!CONTENT_SECURITY_POLICY.contains("unsafe-eval"));
    }

    #[test]
    fn only_the_shell_gets_the_security_policy() {
        assert_eq!(
            content_security_policy("index.html"),
            Some(CONTENT_SECURITY_POLICY)
        );
        for asset in [
            "assets/index-abc123.js",
            "sw.js",
            "manifest.webmanifest",
            "favicon.svg",
        ] {
            assert_eq!(content_security_policy(asset), None, "{asset}");
        }
    }

    #[cfg(not(debug_assertions))]
    #[test]
    fn content_types_follow_the_file_extension() {
        assert_eq!(content_type("index.html"), "text/html");
        assert_eq!(content_type("assets/index-abc123.js"), "text/javascript");
        assert_eq!(content_type("assets/index-abc123.css"), "text/css");
        assert_eq!(content_type("sw.js"), "text/javascript");
        assert_eq!(
            content_type("manifest.webmanifest"),
            "application/manifest+json"
        );
        assert_eq!(content_type("icon-192.png"), "image/png");
        assert_eq!(content_type("logo.png"), "image/png");
        assert_eq!(content_type("data.unknown-ext"), "application/octet-stream");
    }

    #[cfg(debug_assertions)]
    #[tokio::test]
    async fn a_debug_build_serves_no_ui() {
        let response = get_uri("/").await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert_eq!(
            response.headers().get(header::CONTENT_TYPE).unwrap(),
            "application/json"
        );
    }

    #[cfg(not(debug_assertions))]
    #[tokio::test]
    async fn embedded_assets_answer_their_own_paths() {
        let Some(asset) = assets::Ui::iter().next() else {
            return; // `ui/dist` is empty; nothing to assert.
        };
        let response = get_uri(&format!("/{asset}")).await;
        assert_eq!(response.status(), StatusCode::OK, "{asset}");
        assert_eq!(
            response
                .headers()
                .get(header::CONTENT_TYPE)
                .unwrap()
                .to_str()
                .unwrap(),
            content_type(&asset).to_str().unwrap()
        );
    }

    #[cfg(not(debug_assertions))]
    #[tokio::test]
    async fn pwa_assets_are_served_with_revalidation_and_correct_types() {
        if assets::Ui::get("index.html").is_none() {
            return; // `ui/dist` was never built; nothing to assert.
        }
        for (asset, mime) in [
            ("manifest.webmanifest", "application/manifest+json"),
            ("sw.js", "text/javascript"),
            ("registerSW.js", "text/javascript"),
            ("icon-192.png", "image/png"),
            ("icon-512.png", "image/png"),
            ("icon-maskable-512.png", "image/png"),
            ("apple-touch-icon.png", "image/png"),
        ] {
            let response = get_uri(&format!("/{asset}")).await;
            assert_eq!(response.status(), StatusCode::OK, "{asset}");
            assert_eq!(
                response.headers().get(header::CONTENT_TYPE).unwrap(),
                mime,
                "{asset}"
            );
            assert_eq!(
                response.headers().get(header::CACHE_CONTROL).unwrap(),
                "no-cache",
                "{asset}"
            );
        }
    }

    #[cfg(not(debug_assertions))]
    #[tokio::test]
    async fn the_spa_shell_answers_client_side_routes() {
        if assets::Ui::get("index.html").is_none() {
            return; // `ui/dist` was never built; nothing to assert.
        }
        let response = get_uri("/about").await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers().get(header::CONTENT_TYPE).unwrap(),
            "text/html"
        );
        assert_eq!(
            response.headers().get(header::CACHE_CONTROL).unwrap(),
            "no-cache"
        );
        assert_eq!(
            response
                .headers()
                .get(header::CONTENT_SECURITY_POLICY)
                .unwrap(),
            CONTENT_SECURITY_POLICY
        );
        let body = response.into_body().collect().await.unwrap().to_bytes();
        assert!(body.starts_with(b"<!doctype html>"), "shell is index.html");
        let shell = String::from_utf8(body.to_vec()).unwrap();
        assert!(
            shell.contains(r#"href="/manifest.webmanifest""#),
            "shell links the web app manifest"
        );
        assert!(
            shell.contains(r#"src="/registerSW.js""#),
            "shell registers the service worker"
        );
    }
}
