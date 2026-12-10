//! Sanitizes feed HTML before it is stored and later rendered unescaped.
//!
//! Feed content is untrusted, so everything that will reach an HTML sink goes
//! through [`ammonia`] with a small allowlist. Titles and descriptions are plain
//! text and are escaped when rendered, so they are not sanitized here.

use std::{collections::HashSet, sync::LazyLock};

use ammonia::Builder;

/// The tags reader content may use; anything else is stripped. This is a basic
/// subset of ammonia's default allowlist, which already excludes scripting,
/// embedding and form elements.
const TAGS: [&str; 47] = [
    "a",
    "abbr",
    "b",
    "blockquote",
    "br",
    "caption",
    "code",
    "dd",
    "del",
    "div",
    "dl",
    "dt",
    "em",
    "figcaption",
    "figure",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "hr",
    "i",
    "img",
    "ins",
    "kbd",
    "li",
    "mark",
    "ol",
    "p",
    "pre",
    "q",
    "s",
    "small",
    "span",
    "strong",
    "sub",
    "sup",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "tr",
    "u",
    "ul",
];

/// The sanitizer is immutable once built, so one instance is shared.
static SANITIZER: LazyLock<Builder<'static>> = LazyLock::new(|| {
    let mut builder = Builder::default();
    builder.tags(TAGS.into_iter().collect::<HashSet<_>>());
    builder
});

/// Cleans one content body, keeping basic formatting and removing everything
/// that could execute or break out of the reader.
pub(crate) fn content(html: &str) -> String {
    SANITIZER.clean(html).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_and_event_handlers_are_removed() {
        let cleaned = content(
            r#"<p onclick="alert(1)">Hello<script>alert(1)</script><style>p{}</style></p>"#,
        );

        assert_eq!(cleaned, "<p>Hello</p>");
    }

    #[test]
    fn basic_formatting_is_kept() {
        let cleaned =
            content("<p>Hello <strong>world</strong> <em>again</em></p><ul><li>one</li></ul>");

        assert_eq!(
            cleaned,
            "<p>Hello <strong>world</strong> <em>again</em></p><ul><li>one</li></ul>"
        );
    }

    #[test]
    fn dangerous_urls_are_removed() {
        let cleaned = content(
            r#"<a href="javascript:alert(1)">link</a><img src="data:text/html,x" alt="x">"#,
        );

        assert_eq!(
            cleaned,
            r#"<a rel="noopener noreferrer">link</a><img alt="x">"#
        );
    }

    #[test]
    fn tags_outside_the_allowlist_are_stripped() {
        let cleaned = content(r#"<iframe src="https://example.com"></iframe><form><input></form>"#);

        assert_eq!(cleaned, "");
    }
}
