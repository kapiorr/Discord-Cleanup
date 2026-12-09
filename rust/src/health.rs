//! Liveness heartbeat for the Docker `HEALTHCHECK`.
//!
//! The cleanup loop touches a file after every pass that did not hit a network error;
//! `discord-cleaner-bot --healthcheck` succeeds while that file is fresh.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// `HEALTH_FILE`, or `/tmp/healthy`.
pub fn path() -> PathBuf {
    std::env::var_os("HEALTH_FILE")
        .filter(|p| !p.is_empty())
        .map_or_else(|| PathBuf::from("/tmp/healthy"), PathBuf::from)
}

/// How old the heartbeat may be before the bot counts as stuck: three missed passes
/// plus some slack for a slow one.
pub fn max_age(check_interval_secs: u64) -> Duration {
    Duration::from_secs(check_interval_secs.saturating_mul(3).saturating_add(30))
}

/// Refreshes the heartbeat. Failures are ignored: health reporting must never break cleaning.
pub fn beat(path: &Path) {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let _ = std::fs::write(path, now.to_string());
}

/// `Ok` when the heartbeat exists and is younger than `max_age`.
pub fn check(path: &Path, max_age: Duration) -> Result<(), String> {
    let modified = std::fs::metadata(path)
        .and_then(|m| m.modified())
        .map_err(|e| format!("brak heartbeatu ({}): {e}", path.display()))?;
    let age = SystemTime::now()
        .duration_since(modified)
        .unwrap_or(Duration::ZERO);
    if age <= max_age {
        Ok(())
    } else {
        Err(format!(
            "ostatni udany przebieg {}s temu (limit {}s)",
            age.as_secs(),
            max_age.as_secs()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_is_unhealthy() {
        let dir = tempfile::tempdir().unwrap();
        assert!(check(&dir.path().join("nope"), Duration::from_secs(60)).is_err());
    }

    #[test]
    fn fresh_beat_is_healthy_and_stale_one_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("healthy");
        beat(&file);
        assert!(check(&file, Duration::from_secs(60)).is_ok());

        let old = SystemTime::now() - Duration::from_secs(600);
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(old)
            .unwrap();
        let err = check(&file, Duration::from_secs(60)).unwrap_err();
        assert!(err.contains("limit 60s"), "{err}");
    }

    #[test]
    fn max_age_scales_with_interval() {
        assert_eq!(max_age(20), Duration::from_secs(90));
        assert_eq!(max_age(600), Duration::from_secs(1830));
    }
}
