const relativeTimeFormat = new Intl.RelativeTimeFormat(undefined, { numeric: "auto" });

/// How long before or after `now` `date` is, in the reader's locale, for
/// example "3 hours ago".
export function relativeTime(date: string, now = Date.now()) {
  let duration = (new Date(date).getTime() - now) / 1000;
  if (Number.isNaN(duration)) {
    return "";
  }

  const units: [Intl.RelativeTimeFormatUnit, number][] = [
    ["second", 60],
    ["minute", 60],
    ["hour", 24],
    ["day", 7],
    ["week", 4.34524],
    ["month", 12],
    ["year", Number.POSITIVE_INFINITY],
  ];

  for (const [unit, span] of units) {
    if (Math.abs(duration) < span) {
      return relativeTimeFormat.format(Math.round(duration), unit);
    }
    duration /= span;
  }

  return "";
}
