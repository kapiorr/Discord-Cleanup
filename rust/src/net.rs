//! Network-outage bookkeeping and error classification.
//!
//! A short loss of internet/DNS should produce one calm warning and one "restored"
//! message instead of a wall of errors.

use std::sync::atomic::{AtomicBool, Ordering};

use serenity::Error;
use serenity::http::HttpError;
use tracing::{info, warn};

static NETWORK_DOWN: AtomicBool = AtomicBool::new(false);

/// Logs the outage once (the first time it is reported).
pub fn mark_down(reason: &dyn std::fmt::Display, retry_every_secs: u64) {
    if !NETWORK_DOWN.swap(true, Ordering::SeqCst) {
        warn!(
            "Brak połączenia z Discord API (problem sieciowy/DNS): {reason} — ponawiam próby co {retry_every_secs}s."
        );
    }
}

/// Marks an outage without logging (used when the gateway layer already logged it).
pub fn flag_down() {
    NETWORK_DOWN.store(true, Ordering::SeqCst);
}

/// Logs the recovery, but only if an outage was recorded before.
pub fn mark_up() {
    if NETWORK_DOWN.swap(false, Ordering::SeqCst) {
        info!("Połączenie z Discord API zostało przywrócone.");
    }
}

/// True for connection / DNS / timeout / socket problems (as opposed to Discord answering with an error).
pub fn is_network_error(err: &Error) -> bool {
    match err {
        Error::Io(_) | Error::Tungstenite(_) => true,
        Error::Http(HttpError::Request(e)) => e.is_connect() || e.is_timeout() || e.is_request(),
        _ => false,
    }
}

/// HTTP status of an error response from Discord, if there was one.
pub fn http_status(err: &Error) -> Option<u16> {
    match err {
        Error::Http(HttpError::UnsuccessfulRequest(r)) => Some(r.status_code.as_u16()),
        _ => None,
    }
}

pub fn is_forbidden(err: &Error) -> bool {
    http_status(err) == Some(403)
}

/// True when Discord itself failed (5xx) - transient, worth a quiet retry.
pub fn is_server_error(err: &Error) -> bool {
    http_status(err).is_some_and(|s| s >= 500)
}

pub fn is_not_found(err: &Error) -> bool {
    http_status(err) == Some(404)
}

/// Short, single-line description for logs (Discord's own message when it gave one).
pub fn describe(err: &Error) -> String {
    match err {
        Error::Http(HttpError::UnsuccessfulRequest(r)) => {
            let msg = r.error.message.trim();
            let status = r.status_code.to_string();
            // Discord often just echoes the status text ("500: Internal Server Error").
            if msg.is_empty()
                || msg
                    .trim_start_matches(|c: char| c.is_ascii_digit() || c == ':')
                    .trim()
                    == r.status_code.canonical_reason().unwrap_or("")
            {
                status
            } else {
                format!("{}: {}", r.status_code, msg)
            }
        }
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn io_errors_are_network_errors() {
        let e = Error::Io(std::io::Error::new(
            std::io::ErrorKind::ConnectionReset,
            "reset",
        ));
        assert!(is_network_error(&e));
        assert!(!is_forbidden(&e));
    }

    #[test]
    fn other_errors_are_not() {
        assert!(!is_network_error(&Error::Other("x")));
        assert_eq!(http_status(&Error::Other("x")), None);
    }
}
