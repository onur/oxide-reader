//! The date format every timestamp is stored in: ISO 8601 (RFC 3339) in UTC.

use time::{OffsetDateTime, format_description::well_known::Rfc3339};

/// The current time as an ISO 8601 string.
pub(crate) fn now() -> String {
    format(OffsetDateTime::now_utc())
}

/// Formats a date as an ISO 8601 string.
pub(crate) fn format(date: OffsetDateTime) -> String {
    date.format(&Rfc3339)
        .expect("RFC 3339 formatting accepts every valid date")
}

/// The date at `nanoseconds` since the Unix epoch, if it is representable.
pub(crate) fn from_unix_nanos(nanoseconds: i128) -> Option<OffsetDateTime> {
    OffsetDateTime::from_unix_timestamp_nanos(nanoseconds).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_iso_8601_in_utc() {
        let now = now();
        assert!(now.ends_with('Z'), "{now}");
        let date =
            OffsetDateTime::parse(&now, &Rfc3339).expect("the stored date is valid RFC 3339");
        assert_eq!(format(date), now);
    }

    #[test]
    fn unix_nanoseconds_are_converted() {
        let date = from_unix_nanos(1_765_000_000_000_000_000).expect("the date is representable");
        assert_eq!(format(date), "2025-12-06T05:46:40Z");
    }
}
