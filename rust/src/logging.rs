//! Log setup: one line per event, `2026-11-05 03:58:12 [WARN] message`.

use std::fmt;

use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::fmt::time::FormatTime;
use tracing_subscriber::layer::{Context, Layer};
use tracing_subscriber::registry::LookupSpan;

use discord_cleaner_bot::net;

/// `RUST_LOG` wins; the default keeps serenity's gateway chatter at warnings.
pub fn filter() -> EnvFilter {
    EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,serenity=warn,tracing=warn"))
}

struct UtcTime;

impl FormatTime for UtcTime {
    fn format_time(&self, w: &mut Writer<'_>) -> fmt::Result {
        let now = time::OffsetDateTime::now_utc();
        let text = now
            .format(time::macros::format_description!(
                "[year]-[month]-[day] [hour]:[minute]:[second]"
            ))
            .map_err(|_| fmt::Error)?;
        w.write_str(&text)
    }
}

pub fn fmt_layer<S>() -> impl Layer<S>
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    tracing_subscriber::fmt::layer()
        .with_target(false)
        .with_ansi(false)
        .with_timer(UtcTime)
}

/// Remembers that the gateway had trouble, so that the next successful (re)connect
/// is announced with "connection restored". It prints nothing itself.
pub struct OutageLayer;

struct HasMessage(bool);

impl Visit for HasMessage {
    fn record_debug(&mut self, _field: &Field, _value: &dyn fmt::Debug) {
        self.0 = true;
    }
}

impl<S: Subscriber> Layer<S> for OutageLayer {
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let meta = event.metadata();
        if *meta.level() <= Level::WARN && meta.target().starts_with("serenity::gateway") {
            let mut v = HasMessage(false);
            event.record(&mut v);
            net::flag_down();
        }
    }
}
