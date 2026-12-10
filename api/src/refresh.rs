//! Periodically refreshes feeds and stores their entries.
//!
//! A feed is due once its `refresh_interval` (in minutes, one hour by default)
//! has passed since the last attempt. The loop checks for due feeds every minute.

use std::{sync::Arc, time::Duration};

use log::{info, warn};

use crate::{
    db::{Db, RefreshFeed},
    error::Result,
    feed_fetch,
};

/// How often due feeds are looked for. Each feed still controls its own
/// interval, so this only bounds how late a refresh can be.
const CHECK_INTERVAL: Duration = Duration::from_secs(60);

/// The most of an error stored on a feed; the message ships with every list.
const MAX_ERROR_MESSAGE_LENGTH: usize = 500;

/// Refreshes due feeds forever. Failures are logged and do not stop the loop.
pub(crate) async fn run(database: Arc<Db>) {
    loop {
        refresh_due(&database).await;
        tokio::time::sleep(CHECK_INTERVAL).await;
    }
}

/// Refreshes every feed whose interval has elapsed.
async fn refresh_due(database: &Db) {
    let feeds = match database.due_feeds().await {
        Ok(feeds) => feeds,
        Err(error) => {
            warn!("could not list the feeds to refresh: {error}");
            return;
        }
    };

    for feed in feeds {
        if let Err(error) = refresh_feed(database, &feed).await {
            warn!("could not refresh {}: {error}", feed.url);
        }
    }
}

/// Fetches `feed` and stores its entries, recording the attempt even when it
/// fails so a broken feed waits a full interval before it is retried.
pub(crate) async fn refresh_feed(database: &Db, feed: &RefreshFeed) -> Result<()> {
    let result = match feed_fetch::fetch_entries(&feed.url, feed.user_agent.as_deref()).await {
        Ok(entries) => database.save_entries(feed.id, &entries).await,
        Err(error) => Err(error),
    };
    let refresh_error = result
        .as_ref()
        .err()
        .map(|error| error_message(&error.to_string()));
    database
        .mark_feed_refreshed(feed.id, refresh_error.as_deref())
        .await?;
    result?;
    info!("refreshed {}", feed.url);
    Ok(())
}

/// Collapses whitespace to one line and caps the length, keeping the stored
/// error diagnostic text instead of an arbitrarily large payload.
fn error_message(message: &str) -> String {
    let message = message.split_whitespace().collect::<Vec<_>>().join(" ");
    message.chars().take(MAX_ERROR_MESSAGE_LENGTH).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_messages_are_collapsed_and_capped() {
        let message = error_message(&format!("could not fetch\nfeed:   {}", "x".repeat(600)));

        assert_eq!(message.chars().count(), MAX_ERROR_MESSAGE_LENGTH);
        assert!(!message.contains('\n'));
        assert!(message.starts_with("could not fetch feed: "));
    }
}
