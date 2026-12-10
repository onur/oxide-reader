//! Logging for the API.
//!
//! Records go through the `log` facade and are written by `env_logger`, so the
//! verbosity is controlled with `RUST_LOG` (default `info`). Startup is logged at
//! `info`; every request is logged at `debug`, which keeps the default output
//! quiet because a single page load produces several asset requests.

use std::time::Instant;

use axum::{extract::Request, middleware::Next, response::Response};
use log::debug;

/// Starts the logger, honoring `RUST_LOG` and defaulting to `info`.
pub(crate) fn init() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .format_timestamp_secs()
        .init();
}

/// Logs one line per request with its status and how long it took.
pub(crate) async fn log_requests(request: Request, next: Next) -> Response {
    let method = request.method().clone();
    let path = request.uri().path().to_owned();
    let started = Instant::now();

    let response = next.run(request).await;

    debug!(
        "{method} {path} -> {} in {:?}",
        response.status(),
        started.elapsed()
    );
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        Router,
        body::Body,
        http::{Request, StatusCode},
        routing::get,
    };
    use log::{Level, LevelFilter, Log, Metadata, Record};
    use std::sync::{Mutex, Once};
    use tower::ServiceExt;

    /// Records what the middleware logs so a test can inspect the level.
    static RECORDS: Mutex<Vec<(Level, String)>> = Mutex::new(Vec::new());

    struct Capture;

    impl Log for Capture {
        fn enabled(&self, _: &Metadata<'_>) -> bool {
            true
        }

        fn log(&self, record: &Record<'_>) {
            RECORDS
                .lock()
                .unwrap()
                .push((record.level(), record.args().to_string()));
        }

        fn flush(&self) {}
    }

    fn capture() {
        static INIT: Once = Once::new();
        INIT.call_once(|| {
            log::set_logger(&Capture).expect("test logger is installed once");
            log::set_max_level(LevelFilter::Trace);
        });
        RECORDS.lock().unwrap().clear();
    }

    #[tokio::test]
    async fn requests_are_logged_at_debug() {
        capture();
        let app = Router::new()
            .route("/api/health", get(|| async { "ok" }))
            .layer(axum::middleware::from_fn(log_requests));

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/health")
                    .body(Body::empty())
                    .expect("valid request"),
            )
            .await
            .expect("router is infallible");

        assert_eq!(response.status(), StatusCode::OK);
        // Other tests log into the same global buffer, so inspect a copy for the
        // request line rather than holding the lock and asserting the total.
        let records = RECORDS.lock().unwrap().clone();
        let request = records
            .iter()
            .find(|(_, message)| message.starts_with("GET /api/health -> 200"))
            .expect("the request is logged");
        assert_eq!(request.0, Level::Debug, "{records:?}");
    }
}
