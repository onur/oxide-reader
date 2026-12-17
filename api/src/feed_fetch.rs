//! Fetches a feed and the details a newly added feed starts with.
//!
//! The feed itself is required: if it cannot be downloaded or parsed the create
//! request fails. The favicon is best effort — a site that has none, does not
//! answer the icon request, or serves an image that cannot be converted to PNG
//! still produces a feed.

use std::{io::Cursor, sync::LazyLock, time::Duration};

use base64::{Engine, engine::general_purpose::STANDARD};
use feed_rs::parser;
use image::{ImageFormat, ImageReader, Limits};
use reqwest::{Client, Response, Url, header::USER_AGENT};
use scraper::{Html, Selector};

use crate::{
    dates,
    error::{Error, Result},
    sanitize,
};

/// The largest feed accepted, in megabytes, mirrored in the error message.
pub(crate) const FEED_LIMIT_MB: usize = 10;
/// The largest feed accepted in bytes; anything above it is rejected instead of
/// buffered.
pub(crate) const FEED_LIMIT: usize = FEED_LIMIT_MB * 1024 * 1024;
/// The largest site page prefix and icon accepted; both are best effort.
pub(crate) const ASSET_LIMIT: usize = 256 * 1024;
/// The largest favicon dimension stored; the UI shows icons at 16px.
const FAVICON_MAX_DIMENSION: u32 = 64;
/// The largest source favicon dimension decoded, to bound decoder memory.
const FAVICON_DECODE_MAX_DIMENSION: u32 = 4096;
/// The most memory one favicon conversion may allocate.
const FAVICON_MAX_ALLOC: u64 = 64 * 1024 * 1024;
/// The favicon must not extend the create request's latency much.
const FAVICON_TIMEOUT: Duration = Duration::from_secs(5);

/// The HTTP client shared by every fetch, so its connection pool is reused.
static HTTP: LazyLock<Client> = LazyLock::new(|| {
    Client::builder()
        .user_agent(concat!("oxide-reader/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(15))
        .build()
        .expect("the HTTP client is configured correctly")
});

/// The details read from a feed when it is added.
#[derive(Debug, Default)]
pub(crate) struct FeedDetails {
    pub title: Option<String>,
    pub site_url: Option<String>,
    pub description: Option<String>,
    pub favicon: Option<String>,
    pub favicon_mime_type: Option<String>,
    pub entries: Vec<EntryDetails>,
}

/// One entry read from a feed and ready to be stored.
#[derive(Debug, Clone)]
pub(crate) struct EntryDetails {
    pub guid: String,
    pub url: Option<String>,
    pub title: Option<String>,
    pub author: Option<String>,
    pub content: Option<String>,
    pub published_at: Option<String>,
}

/// Downloads and parses `url`, filling the feed's details, its entries, and the
/// site's favicon when one can be found.
pub(crate) async fn fetch(url: &str, user_agent: Option<&str>) -> Result<FeedDetails> {
    let feed = download(url, user_agent).await?;

    let site_url = feed_site_url(&feed, url);
    let favicon = match site_url.as_deref() {
        Some(site_url) => tokio::time::timeout(FAVICON_TIMEOUT, fetch_favicon(site_url))
            .await
            .ok()
            .flatten(),
        None => None,
    };

    Ok(FeedDetails {
        title: feed.title.as_ref().map(|title| title.content.clone()),
        site_url,
        description: feed
            .description
            .as_ref()
            .map(|description| description.content.clone()),
        favicon_mime_type: favicon.as_ref().map(|_| "image/png".to_owned()),
        favicon,
        entries: feed_entries(&feed),
    })
}

/// Downloads and parses `url`, returning only its entries. Refreshing a feed
/// does not need its details or favicon again.
pub(crate) async fn fetch_entries(
    url: &str,
    user_agent: Option<&str>,
) -> Result<Vec<EntryDetails>> {
    let feed = download(url, user_agent).await?;
    Ok(feed_entries(&feed))
}

/// Downloads and parses the feed at `url`, overriding the default user agent
/// when one is configured for the feed.
async fn download(url: &str, user_agent: Option<&str>) -> Result<feed_rs::model::Feed> {
    let mut request = HTTP.get(url);
    if let Some(user_agent) = user_agent {
        request = request.header(USER_AGENT, user_agent);
    }
    let response = request.send().await?.error_for_status()?;
    let bytes = read_capped(response, FEED_LIMIT)
        .await?
        .ok_or(Error::FeedTooLarge(FEED_LIMIT_MB))?;
    Ok(parser::parse(bytes.as_slice())?)
}

/// Maps the feed's entries to the values stored for the reader, sanitizing the
/// content that will later be rendered as HTML.
fn feed_entries(feed: &feed_rs::model::Feed) -> Vec<EntryDetails> {
    feed.entries
        .iter()
        .map(|entry| EntryDetails {
            guid: entry.id.clone(),
            url: entry
                .links
                .iter()
                .find(|link| link.rel.as_deref().is_none_or(|rel| rel == "alternate"))
                .or_else(|| entry.links.first())
                .map(|link| link.href.clone()),
            title: entry.title.as_ref().map(|title| title.content.clone()),
            author: entry
                .authors
                .first()
                .and_then(|author| author.name.clone().or_else(|| author.email.clone())),
            content: entry_content(entry),
            published_at: entry_published_at(entry),
        })
        .collect()
}

/// The entry's publication date, falling back to its update date, as ISO 8601.
fn entry_published_at(entry: &feed_rs::model::Entry) -> Option<String> {
    let timestamp = entry
        .published
        .as_ref()
        .or(entry.updated.as_ref())?
        .timestamp();
    let nanoseconds = i128::from(timestamp.as_second()) * 1_000_000_000
        + i128::from(timestamp.subsec_nanosecond());
    dates::from_unix_nanos(nanoseconds).map(dates::format)
}

/// The body shown for an entry: its content when there is one, otherwise its
/// summary. Anything rendered as HTML is sanitized first.
fn entry_content(entry: &feed_rs::model::Entry) -> Option<String> {
    let body = entry
        .content
        .as_ref()
        .and_then(|content| content.body.as_deref())
        .filter(|body| !body.trim().is_empty())
        .or_else(|| {
            entry
                .summary
                .as_ref()
                .map(|summary| summary.content.as_str())
        })?;
    Some(sanitize::content(body))
}

/// Reads at most the first `limit` bytes of the body.
async fn read_prefix(
    mut response: Response,
    limit: usize,
) -> std::result::Result<Vec<u8>, reqwest::Error> {
    let mut body = Vec::new();
    while body.len() < limit {
        let Some(chunk) = response.chunk().await? else {
            break;
        };
        let remaining = limit - body.len();
        body.extend_from_slice(&chunk[..chunk.len().min(remaining)]);
    }
    Ok(body)
}

/// Reads the body, returning `None` when it is larger than `limit` bytes.
async fn read_capped(
    mut response: Response,
    limit: usize,
) -> std::result::Result<Option<Vec<u8>>, reqwest::Error> {
    if response
        .content_length()
        .is_some_and(|length| length > limit as u64)
    {
        return Ok(None);
    }

    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if body.len().saturating_add(chunk.len()) > limit {
            return Ok(None);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(Some(body))
}

/// The feed's website, resolved against the feed URL when it is relative.
fn feed_site_url(feed: &feed_rs::model::Feed, feed_url: &str) -> Option<String> {
    let link = feed
        .links
        .iter()
        .find(|link| link.rel.as_deref().is_none_or(|rel| rel == "alternate"))
        .or_else(|| feed.links.first())?;
    Url::parse(feed_url)
        .ok()?
        .join(&link.href)
        .ok()
        .map(|url| url.to_string())
}

/// The base64 encoded PNG favicon of `site_url`, if the site has one that can
/// be downloaded and converted. Declared icons are tried in document order,
/// then `/favicon.ico`.
async fn fetch_favicon(site_url: &str) -> Option<String> {
    let site = Url::parse(site_url).ok()?;
    let mut candidates = Vec::new();
    for icon_url in declared_icons(&site).await {
        if !candidates.contains(&icon_url) {
            candidates.push(icon_url);
        }
    }
    if let Ok(fallback) = site.join("/favicon.ico")
        && !candidates.contains(&fallback)
    {
        candidates.push(fallback);
    }

    for icon_url in candidates {
        if let Some(favicon) = fetch_icon(&icon_url).await {
            return Some(favicon);
        }
    }
    None
}

/// The http(s) icons the site declares in its HTML, in document order.
async fn declared_icons(site: &Url) -> Vec<Url> {
    let response = match HTTP
        .get(site.clone())
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
    {
        Ok(response) => response,
        Err(_) => return Vec::new(),
    };
    let Ok(body) = read_prefix(response, ASSET_LIMIT).await else {
        return Vec::new();
    };
    let document = Html::parse_document(&String::from_utf8_lossy(&body));
    let selector = Selector::parse(r#"link[rel~="icon"], link[rel="apple-touch-icon"]"#)
        .expect("the icon selector is valid");

    document
        .select(&selector)
        .filter_map(|element| element.value().attr("href"))
        .filter_map(|href| site.join(href).ok())
        .filter(|icon_url| matches!(icon_url.scheme(), "http" | "https"))
        .collect()
}

/// Downloads one icon URL and converts it to a base64 encoded PNG, returning
/// `None` when it cannot be decoded or converted.
async fn fetch_icon(icon_url: &Url) -> Option<String> {
    let response = HTTP
        .get(icon_url.clone())
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let bytes = read_capped(response, ASSET_LIMIT).await.ok().flatten()?;
    let png = convert_to_png(&bytes)?;

    Some(STANDARD.encode(png))
}

/// Decodes any supported image format in `bytes`, scales it down to fit
/// [`FAVICON_MAX_DIMENSION`], and encodes it as PNG.
fn convert_to_png(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(FAVICON_DECODE_MAX_DIMENSION);
    limits.max_image_height = Some(FAVICON_DECODE_MAX_DIMENSION);
    limits.max_alloc = Some(FAVICON_MAX_ALLOC);
    reader.limits(limits);
    let mut image = reader.decode().ok()?;
    if image.width() > FAVICON_MAX_DIMENSION || image.height() > FAVICON_MAX_DIMENSION {
        image = image.resize(
            FAVICON_MAX_DIMENSION,
            FAVICON_MAX_DIMENSION,
            image::imageops::FilterType::Lanczos3,
        );
    }

    let mut png = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .ok()?;
    (png.len() <= ASSET_LIMIT).then_some(png)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, Rgb, RgbImage, Rgba, RgbaImage};

    #[test]
    fn favicons_are_converted_to_png() {
        let rgb = DynamicImage::ImageRgb8(RgbImage::from_pixel(2, 2, Rgb([12, 34, 56])));
        let rgba = DynamicImage::ImageRgba8(RgbaImage::from_pixel(2, 2, Rgba([12, 34, 56, 255])));
        for (format, icon) in [
            (ImageFormat::Ico, &rgba),
            (ImageFormat::Gif, &rgba),
            (ImageFormat::Jpeg, &rgb),
            (ImageFormat::WebP, &rgba),
            (ImageFormat::Bmp, &rgb),
        ] {
            let mut input = Cursor::new(Vec::new());
            icon.write_to(&mut input, format)
                .unwrap_or_else(|error| panic!("the {format:?} test icon encodes: {error}"));

            let png = convert_to_png(input.get_ref())
                .unwrap_or_else(|| panic!("the {format:?} icon converts"));

            assert_eq!(
                image::guess_format(&png).ok(),
                Some(ImageFormat::Png),
                "{format:?}"
            );
            let decoded = image::load_from_memory(&png).expect("the converted PNG decodes");
            assert_eq!((decoded.width(), decoded.height()), (2, 2), "{format:?}");
        }
    }

    #[test]
    fn large_favicons_are_downscaled() {
        let icon = DynamicImage::ImageRgb8(RgbImage::from_pixel(128, 64, Rgb([12, 34, 56])));
        let mut input = Cursor::new(Vec::new());
        icon.write_to(&mut input, ImageFormat::Png)
            .expect("the test icon encodes");

        let png = convert_to_png(input.get_ref()).expect("the icon converts");

        let decoded = image::load_from_memory(&png).expect("the converted PNG decodes");
        assert_eq!(
            (decoded.width(), decoded.height()),
            (FAVICON_MAX_DIMENSION, FAVICON_MAX_DIMENSION / 2)
        );
    }

    #[test]
    fn unreadable_favicons_do_not_convert() {
        assert!(convert_to_png(b"not an image").is_none());
        assert!(convert_to_png(&[]).is_none());
    }

    #[test]
    fn entries_are_mapped_and_content_is_sanitized() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
            <rss version="2.0"><channel>
              <title>Example Feed</title>
              <link>https://example.com</link>
              <description>A test feed</description>
              <item>
                <title>First Entry</title>
                <link>https://example.com/first</link>
                <guid isPermaLink="false">first-entry</guid>
                <author>jane@example.com</author>
                <pubDate>Mon, 01 Dec 2025 10:00:00 GMT</pubDate>
                <description><![CDATA[
                  <p onclick="alert(1)">Hello<script>alert(1)</script>
                  <a href="javascript:alert(1)">link</a></p>
                ]]></description>
              </item>
            </channel></rss>"#;
        let feed = parser::parse(xml.as_bytes()).expect("the feed parses");

        let entries = feed_entries(&feed);

        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].guid, "first-entry");
        assert_eq!(entries[0].url.as_deref(), Some("https://example.com/first"));
        assert_eq!(entries[0].title.as_deref(), Some("First Entry"));
        assert_eq!(
            entries[0].published_at.as_deref(),
            Some("2025-12-01T10:00:00Z")
        );
        let content = entries[0].content.as_deref().expect("content is mapped");
        assert!(content.contains("<p>Hello"), "{content}");
        assert!(!content.contains("script"), "{content}");
        assert!(!content.contains("onclick"), "{content}");
        assert!(!content.contains("javascript:"), "{content}");
    }

    #[test]
    fn an_entry_without_content_falls_back_to_its_summary() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
            <rss version="2.0"><channel>
              <title>Example Feed</title>
              <description>A test feed</description>
              <item>
                <title>Only a summary</title>
                <guid>summary-entry</guid>
                <description><![CDATA[<p>Summary text</p>]]></description>
              </item>
            </channel></rss>"#;
        let feed = parser::parse(xml.as_bytes()).expect("the feed parses");

        let entries = feed_entries(&feed);

        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].content.as_deref(), Some("<p>Summary text</p>"));
    }
}
