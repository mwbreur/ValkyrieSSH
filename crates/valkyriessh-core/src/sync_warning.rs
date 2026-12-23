//! Issue #291: app-config read failures must be *visible*, deduplicated and
//! cleared on recovery — never swallowed by `Err(_) => continue`. The background
//! sync loop re-reads the config every tick; this module classifies a read
//! failure and decides when a warning should be emitted, repeated or cleared.
//!
//! Invariants:
//! - no secret material is ever part of a warning (the config file may hold URLs
//!   and usernames but never the sync key — warnings carry only category + count);
//! - transient failures are retried quietly for a few ticks before surfacing;
//! - persistent/actionable failures (malformed, permission-denied) surface at once;
//! - an identical warning is emitted once, not every tick; recovery clears it once.

use anyhow::Error;

/// What kind of config-read failure occurred. Classification mirrors what
/// [`crate::config::app_config::load_app_config`] can produce: a missing or
/// unreadable file (transient IO), an unwritable/unreadable permission problem,
/// or content that will not parse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigReadFailure {
    /// The config is absent or temporarily unreadable — retry quietly.
    Unavailable,
    /// Permission denied on the file — persistent until the user acts.
    PermissionDenied,
    /// The content does not parse — persistent until the file is fixed.
    Malformed,
}

/// Classify an anyhow error from `load_app_config`. IO kinds are recovered by
/// walking the error chain; parse failures are recognised by the context text
/// `load_app_config` attaches ("Failed to parse config: …"). Anything unknown
/// counts as transient (retry quietly), never as a false alarm.
pub fn classify_config_read_error(err: &Error) -> ConfigReadFailure {
    for cause in err.chain() {
        if let Some(io) = cause.downcast_ref::<std::io::Error>() {
            match io.kind() {
                std::io::ErrorKind::PermissionDenied => return ConfigReadFailure::PermissionDenied,
                _ => return ConfigReadFailure::Unavailable,
            }
        }
    }
    if err.to_string().contains("Failed to parse config") {
        return ConfigReadFailure::Malformed;
    }
    ConfigReadFailure::Unavailable
}

/// How many consecutive transient ticks stay silent before the first warning.
const TRANSIENT_WARN_AFTER: u32 = 3;

/// One observed read result, reduced to what the UI should hear.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchSignal {
    /// Nothing new — stay quiet.
    Silent,
    /// Emit this warning message (deduplicated: same message once only).
    Emit(String),
    /// A previously emitted warning is now stale — clear it once.
    Cleared,
}

/// Tracks consecutive config-read failures and deduplicates warnings across
/// ticks. Pure state machine, no I/O — unit-tested below and driven by the GUI
/// background loop.
#[derive(Debug, Default)]
pub struct ConfigReadWatch {
    consecutive: u32,
    /// The message currently shown to the user; `None` when nothing is shown.
    shown: Option<String>,
}

impl ConfigReadWatch {
    /// Observe a successful read: any shown warning clears exactly once.
    pub fn observe_ok(&mut self) -> WatchSignal {
        self.consecutive = 0;
        if self.shown.take().is_some() {
            WatchSignal::Cleared
        } else {
            WatchSignal::Silent
        }
    }

    /// Observe a failed read and classify it. Transient failures stay silent
    /// for [`TRANSIENT_WARN_AFTER`] ticks; persistent ones surface immediately.
    /// Repeated identical warnings deduplicate to `Silent`.
    pub fn observe_err(&mut self, err: &Error) -> WatchSignal {
        self.consecutive += 1;
        let failure = classify_config_read_error(err);
        let message = match failure {
            ConfigReadFailure::Malformed => {
                "Cloud-sync config could not be read — the file is malformed. \
                 Background sync is paused until the file is fixed."
                    .to_string()
            }
            ConfigReadFailure::PermissionDenied => {
                "Cloud-sync config could not be read — permission denied. \
                 Background sync is paused until access is restored."
                    .to_string()
            }
            ConfigReadFailure::Unavailable if self.consecutive >= TRANSIENT_WARN_AFTER => {
                format!(
                    "Cloud-sync config is temporarily unreadable ({} attempts). \
                     Background sync is deferred until it reads again.",
                    self.consecutive
                )
            }
            // Transient and still below the threshold: retry quietly.
            ConfigReadFailure::Unavailable => return WatchSignal::Silent,
        };
        if self.shown.as_deref() == Some(message.as_str()) {
            return WatchSignal::Silent; // identical warning already shown — dedupe
        }
        self.shown = Some(message.clone());
        WatchSignal::Emit(message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Error;

    fn malformed() -> Error {
        anyhow::anyhow!("toml parse error at line 3")
            .context("Failed to parse config: /home/x/.config/valkyriessh/config.toml")
    }
    fn io_err(kind: std::io::ErrorKind, msg: &str) -> Error {
        anyhow::Error::new(std::io::Error::from(kind)).context(msg.to_string())
    }
    fn permission() -> Error {
        io_err(
            std::io::ErrorKind::PermissionDenied,
            "Failed to read config: /home/x/config.toml",
        )
    }
    fn unavailable() -> Error {
        io_err(
            std::io::ErrorKind::NotFound,
            "Failed to read config: /home/x/config.toml",
        )
    }

    #[test]
    fn classify_recognises_each_failure_kind() {
        assert_eq!(
            classify_config_read_error(&malformed()),
            ConfigReadFailure::Malformed
        );
        assert_eq!(
            classify_config_read_error(&permission()),
            ConfigReadFailure::PermissionDenied
        );
        assert_eq!(
            classify_config_read_error(&unavailable()),
            ConfigReadFailure::Unavailable
        );
    }

    #[test]
    fn transient_failures_stay_silent_until_threshold_then_warn() {
        let mut w = ConfigReadWatch::default();
        assert_eq!(w.observe_err(&unavailable()), WatchSignal::Silent);
        assert_eq!(w.observe_err(&unavailable()), WatchSignal::Silent);
        match w.observe_err(&unavailable()) {
            WatchSignal::Emit(m) => assert!(m.contains("3 attempts"), "{m}"),
            other => panic!("expected Emit at threshold, got {other:?}"),
        }
    }

    #[test]
    fn identical_repeated_warnings_are_deduplicated() {
        let mut w = ConfigReadWatch::default();
        assert!(matches!(w.observe_err(&malformed()), WatchSignal::Emit(_)));
        assert_eq!(w.observe_err(&malformed()), WatchSignal::Silent);
        assert_eq!(w.observe_err(&malformed()), WatchSignal::Silent);
    }

    #[test]
    fn recovery_clears_the_warning_exactly_once() {
        let mut w = ConfigReadWatch::default();
        assert!(matches!(w.observe_err(&permission()), WatchSignal::Emit(_)));
        assert_eq!(w.observe_ok(), WatchSignal::Cleared);
        // Further successes stay quiet, and the counter resets.
        assert_eq!(w.observe_ok(), WatchSignal::Silent);
        assert_eq!(w.observe_err(&unavailable()), WatchSignal::Silent);
    }

    #[test]
    fn warnings_never_carry_secret_material() {
        let mut w = ConfigReadWatch::default();
        let sig = w.observe_err(&malformed());
        let msg = match sig {
            WatchSignal::Emit(m) => m,
            other => panic!("expected Emit, got {other:?}"),
        };
        // Only category + remedy text; no path content beyond the generic config reference.
        assert!(msg.contains("malformed"));
        assert!(!msg.to_lowercase().contains("key"));
    }
}
