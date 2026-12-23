//! Clock helpers.

use chrono::{DateTime, Local};
use futures::stream::Stream;
use tokio::time::{Duration, interval};
use tokio_stream::wrappers::IntervalStream;

/// Wall-clock now (local).
pub fn now() -> DateTime<Local> {
    Local::now()
}

/// Bar-style time label, e.g. `Fri 04 Jul · 13:37`.
pub fn bar_label(dt: &DateTime<Local>) -> String {
    dt.format("%a %d %b · %H:%M").to_string()
}

/// A `Stream` that ticks at `period` and yields the current local time.
pub fn tick_stream(period: Duration) -> impl Stream<Item = DateTime<Local>> {
    use futures::StreamExt as _;
    IntervalStream::new(interval(period)).map(|_| now())
}
