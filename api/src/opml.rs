//! Imports feeds from an OPML file.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use axum::{Json, body::Body, extract::State};
use futures_util::{StreamExt, stream};
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use serde::Serialize;
use utoipa::ToSchema;

use crate::{
    categories::{Category, UNCATEGORIZED_ID},
    db::Db,
    error::{Error, ErrorBody, Result},
    feed_fetch,
    feeds::Feed,
};

/// The largest OPML file accepted, in bytes.
pub(crate) const OPML_LIMIT: usize = 1024 * 1024;
/// The most feed outlines accepted in one file.
const MAX_FEEDS: usize = 500;
/// How many feeds are fetched and created at the same time.
const CONCURRENCY: usize = 8;

/// A feed URL that could not be imported and why.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct OpmlImportFailure {
    pub url: String,
    pub reason: String,
}

/// The result of importing an OPML file.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct OpmlImportResult {
    pub imported: Vec<Feed>,
    pub skipped: Vec<String>,
    pub failed: Vec<OpmlImportFailure>,
    /// Categories created for top-level folder outlines, in creation order.
    pub created_categories: Vec<Category>,
}

enum Outcome {
    Imported(Feed),
    Skipped(String),
    Failed(OpmlImportFailure),
}

struct ParsedFeed {
    url: String,
    category: Option<String>,
}

struct ParsedOpml {
    feeds: Vec<ParsedFeed>,
    folders: Vec<String>,
}

/// Parses an OPML document into its feed outlines, in document order, with the
/// category name of the top-level folder each feed belongs to.
fn parse_opml(xml: &str) -> Result<ParsedOpml> {
    let malformed = || Error::BadRequest("malformed OPML XML");
    let mut reader = Reader::from_str(xml);
    let mut elements: Vec<String> = Vec::new();
    let mut root_seen = false;
    let mut body_seen = false;
    let mut body_depth = 0usize;
    let mut in_body = false;
    let mut skip_depth: Option<usize> = None;
    let mut active_folder: Option<String> = None;
    let mut folder_depth: Option<usize> = None;
    let mut feeds = Vec::new();
    let mut folders: Vec<String> = Vec::new();

    loop {
        match reader.read_event().map_err(|_| malformed())? {
            Event::Start(element) => {
                let name = element.name().as_ref().to_owned();
                let mut starts_body = false;
                if elements.is_empty() {
                    if root_seen || name != "opml" {
                        return Err(Error::BadRequest("OPML root element must be <opml>"));
                    }
                    root_seen = true;
                } else if elements.len() == 1 && elements[0] == "opml" && name == "body" {
                    body_seen = true;
                    in_body = true;
                    starts_body = true;
                }
                let is_outline = in_body && skip_depth.is_none() && name == "outline";
                let is_top_level = is_outline && elements.len() == body_depth;
                let depth = elements.len() + 1;
                elements.push(name);
                if starts_body {
                    body_depth = elements.len();
                }
                if is_outline {
                    if let Some(url) = attribute(&element, "xmlUrl").map_err(|_| malformed())? {
                        feeds.push(ParsedFeed {
                            url,
                            category: active_folder.clone(),
                        });
                        // Children of an outline that is itself a feed are ignored.
                        skip_depth = Some(depth);
                    } else if is_top_level {
                        let folder = folder_name(&element).map_err(|_| malformed())?;
                        if let Some(name) = &folder
                            && !folders.contains(name)
                        {
                            folders.push(name.clone());
                        }
                        active_folder = folder;
                        folder_depth = Some(depth);
                    }
                }
            }
            Event::Empty(element) => {
                let name = element.name().as_ref().to_owned();
                if elements.is_empty() {
                    if root_seen || name != "opml" {
                        return Err(Error::BadRequest("OPML root element must be <opml>"));
                    }
                    root_seen = true;
                } else if elements.len() == 1 && elements[0] == "opml" && name == "body" {
                    body_seen = true;
                } else if in_body && skip_depth.is_none() && name == "outline" {
                    if let Some(url) = attribute(&element, "xmlUrl").map_err(|_| malformed())? {
                        feeds.push(ParsedFeed {
                            url,
                            category: active_folder.clone(),
                        });
                    } else if elements.len() == body_depth
                        && let Some(name) = folder_name(&element).map_err(|_| malformed())?
                        && !folders.contains(&name)
                    {
                        folders.push(name);
                    }
                }
            }
            Event::End(element) => {
                let name = element.name().as_ref().to_owned();
                let Some(open) = elements.pop() else {
                    return Err(malformed());
                };
                if open != name {
                    return Err(malformed());
                }
                if skip_depth.is_some_and(|depth| elements.len() < depth) {
                    skip_depth = None;
                }
                if folder_depth.is_some_and(|depth| elements.len() < depth) {
                    folder_depth = None;
                    active_folder = None;
                }
                if in_body && elements.len() < body_depth {
                    in_body = false;
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }

    if !root_seen || !elements.is_empty() {
        return Err(malformed());
    }
    if !body_seen {
        return Err(Error::BadRequest("OPML is missing <body>"));
    }
    if feeds.is_empty() {
        return Err(Error::BadRequest("OPML contains no feeds"));
    }
    if feeds.len() > MAX_FEEDS {
        return Err(Error::BadRequest("OPML contains more than 500 feeds"));
    }
    Ok(ParsedOpml { feeds, folders })
}

fn attribute(element: &BytesStart<'_>, name: &str) -> quick_xml::Result<Option<String>> {
    for attribute in element.attributes() {
        let attribute = attribute?;
        if attribute.key.as_ref() == name {
            let value = attribute.normalized_value(quick_xml::XmlVersion::Implicit1_0)?;
            return Ok(Some(value.into_owned()));
        }
    }
    Ok(None)
}

/// The name of a folder outline: `text`, falling back to `title`, trimmed.
fn folder_name(element: &BytesStart<'_>) -> quick_xml::Result<Option<String>> {
    for name in ["text", "title"] {
        if let Some(value) = attribute(element, name)? {
            let value = value.trim();
            if !value.is_empty() {
                return Ok(Some(value.to_owned()));
            }
        }
    }
    Ok(None)
}

/// Rejects a URL that cannot be fetched as a feed before any request is made.
fn validate_url(url: &str) -> std::result::Result<(), &'static str> {
    if url.is_empty() {
        return Err("feed URL must not be empty");
    }
    let parsed =
        reqwest::Url::parse(url).map_err(|_| "feed URL must be an absolute http(s) URL")?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("feed URL must use http or https");
    }
    Ok(())
}

async fn import_feed(database: &Db, url: String, category_id: i64) -> Outcome {
    let details = match feed_fetch::fetch(&url, None).await {
        Ok(details) => details,
        Err(error) => {
            return Outcome::Failed(OpmlImportFailure {
                url,
                reason: error.to_string(),
            });
        }
    };
    match database.create_feed(&url, category_id, &details).await {
        Ok(feed) => Outcome::Imported(feed),
        Err(Error::Conflict(_)) => Outcome::Skipped(url),
        Err(error) => Outcome::Failed(OpmlImportFailure {
            url,
            reason: error.to_string(),
        }),
    }
}

#[utoipa::path(
    post,
    path = "/api/opml/import",
    operation_id = "importOpml",
    request_body(content = String, content_type = "application/xml"),
    responses(
        (status = 200, description = "The feeds imported, skipped, and failed from the file", body = OpmlImportResult),
        (status = 400, description = "The file is too large, malformed, not OPML, missing its body, has no feeds, or has more than 500 feed outlines", body = ErrorBody)
    )
)]
pub(crate) async fn import(
    State(database): State<Arc<Db>>,
    body: Body,
) -> Result<Json<OpmlImportResult>> {
    let bytes = axum::body::to_bytes(body, OPML_LIMIT)
        .await
        .map_err(|_| Error::BadRequest("OPML file is larger than 1 MB"))?;
    let xml = std::str::from_utf8(&bytes)
        .map_err(|_| Error::BadRequest("OPML file must be UTF-8 XML"))?;
    let ParsedOpml { feeds, folders } = parse_opml(xml)?;

    let mut category_ids: HashMap<String, i64> = database
        .list_categories()
        .await?
        .into_iter()
        .map(|category| (category.name, category.id))
        .collect();
    let mut created_categories = Vec::new();
    for name in folders {
        if category_ids.contains_key(&name) {
            continue;
        }
        let category = database.create_category(&name).await?;
        category_ids.insert(category.name.clone(), category.id);
        created_categories.push(category);
    }

    let existing: HashSet<String> = database.feed_urls().await?.into_iter().collect();
    let mut seen = HashSet::new();
    let mut outcomes: Vec<(usize, Outcome)> = Vec::with_capacity(feeds.len());
    let mut pending = Vec::new();

    for (index, feed) in feeds.into_iter().enumerate() {
        let url = feed.url.trim().to_owned();
        if !seen.insert(url.clone()) || existing.contains(&url) {
            outcomes.push((index, Outcome::Skipped(url)));
            continue;
        }
        if let Err(reason) = validate_url(&url) {
            outcomes.push((
                index,
                Outcome::Failed(OpmlImportFailure {
                    url,
                    reason: reason.to_owned(),
                }),
            ));
            continue;
        }
        let category_id = feed
            .category
            .as_deref()
            .and_then(|name| category_ids.get(name).copied())
            .unwrap_or(UNCATEGORIZED_ID);
        pending.push((index, url, category_id));
    }

    let fetched: Vec<(usize, Outcome)> = stream::iter(pending)
        .map(|(index, url, category_id)| {
            let database = Arc::clone(&database);
            async move { (index, import_feed(&database, url, category_id).await) }
        })
        .buffer_unordered(CONCURRENCY)
        .collect()
        .await;
    outcomes.extend(fetched);
    outcomes.sort_by_key(|(index, _)| *index);

    let mut result = OpmlImportResult {
        imported: Vec::new(),
        skipped: Vec::new(),
        failed: Vec::new(),
        created_categories,
    };
    for (_, outcome) in outcomes {
        match outcome {
            Outcome::Imported(feed) => result.imported.push(feed),
            Outcome::Skipped(url) => result.skipped.push(url),
            Outcome::Failed(failure) => result.failed.push(failure),
        }
    }
    Ok(Json(result))
}
