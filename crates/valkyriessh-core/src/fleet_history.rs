//! Redacted persistence for fleet-operation history (#222 — F3 of #189).
//!
//! Follows the sync-history secret-free rule (allowlist pattern, #205 wave-1):
//! only an allowlisted set of fields is ever written to disk — operation label,
//! host names, outcome counts and short per-host output excerpts. Excerpts are
//! scrubbed with [`crate::ai::redact`] **inside** [`record_entry`], so redaction
//! is structural: a caller cannot persist raw credential material by accident.
//! Entries are JSON files under `<app config>/fleet/ops-history`, written
//! atomically (temp + rename). Corrupt or unreadable entries are skipped, never
//! fatal. Opt-out lives in [`crate::config`] (`fleet_history_enabled`, default
//! on) and is honoured by [`record_fleet_op`], the entry point UIs call after a
//! fleet operation finishes.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// Directory name under `<app config>/fleet/` holding the JSON entries.
pub const HISTORY_DIR_NAME: &str = "ops-history";

/// Default retention cap for [`prune_history`] callers that want a bounded log.
pub const DEFAULT_KEEP_ENTRIES: usize = 100;

/// Per-host excerpt cap applied after redaction, so history files stay small.
pub const EXCERPT_CAP_CHARS: usize = 400;

/// One persisted fleet operation. All strings are already safe to store; see
/// the module docs — [`record_entry`] enforces redaction of `outputs`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FleetOpHistoryEntry {
    pub timestamp_unix: i64,
    /// Snippet label (name or id) of the operation that ran.
    pub op_label: String,
    /// Hosts the op was run against (allowlisted: names only, no credentials).
    pub hosts: Vec<String>,
    pub completed: usize,
    pub failed: usize,
    pub cancelled: usize,
    /// (host, redacted excerpt) pairs — excerpts capped to [`EXCERPT_CAP_CHARS`].
    pub outputs: Vec<(String, String)>,
}

/// Platform default history directory: `<app config>/fleet/ops-history`.
pub fn fleet_history_dir() -> Option<PathBuf> {
    crate::utils::platform::app_config_dir().map(|d| d.join("fleet").join(HISTORY_DIR_NAME))
}

/// Redact and cap one output excerpt. Applied by [`record_entry`]; safe to call
/// directly when previewing before a run (the confirm dialog shows the same text).
pub fn redacted_excerpt(text: &str) -> String {
    let redacted = crate::ai::redact(text);
    if redacted.chars().count() <= EXCERPT_CAP_CHARS {
        return redacted;
    }
    let mut out: String = redacted.chars().take(EXCERPT_CAP_CHARS).collect();
    out.push('…');
    out
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Persist JSON through the same owner-only, unique-temp, no-follow and
/// fsync+rename writer used for other sensitive application configuration.
fn atomic_write_json(path: &Path, value: &serde_json::Value) -> io::Result<()> {
    let body = serde_json::to_vec_pretty(value)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    crate::config::write_private_file(path, &body).map_err(io::Error::other)
}

/// Persist one entry under `dir`, redacting excerpts first. Returns the file.
pub fn record_entry(dir: &Path, entry: &FleetOpHistoryEntry) -> io::Result<PathBuf> {
    let stamped = FleetOpHistoryEntry {
        timestamp_unix: if entry.timestamp_unix == 0 {
            now_unix()
        } else {
            entry.timestamp_unix
        },
        op_label: entry.op_label.clone(),
        hosts: entry.hosts.clone(),
        completed: entry.completed,
        failed: entry.failed,
        cancelled: entry.cancelled,
        outputs: entry
            .outputs
            .iter()
            .map(|(host, text)| (host.clone(), redacted_excerpt(text)))
            .collect(),
    };
    // Nanosecond suffix avoids collisions within one second without a counter.
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let name = format!("{}-{:09}.json", stamped.timestamp_unix, nanos);
    let path = dir.join(name);
    atomic_write_json(
        &path,
        &serde_json::to_value(&stamped).expect("entry serializes"),
    )?;
    Ok(path)
}

/// List entries newest first. Corrupt or partial files are skipped silently —
/// same philosophy as [`crate::sync_history`]: interrupted writes are never
/// restorable, and a bad entry must not wedge the history screen.
pub fn list_history(dir: &Path) -> Vec<FleetOpHistoryEntry> {
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entries: Vec<(PathBuf, FleetOpHistoryEntry)> = Vec::new();
    for res in read.flatten() {
        let path = res.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        match fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<FleetOpHistoryEntry>(&bytes).ok())
        {
            Some(entry) => entries.push((path, entry)),
            None => continue,
        }
    }
    entries.sort_by_key(|e| std::cmp::Reverse(e.1.timestamp_unix));
    entries.into_iter().map(|(_, e)| e).collect()
}

/// Keep only the newest `keep` entries; returns how many files were removed.
pub fn prune_history(dir: &Path, keep: usize) -> io::Result<usize> {
    let Ok(read) = fs::read_dir(dir) else {
        return Ok(0);
    };
    let mut paths: Vec<PathBuf> = read
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
        .collect();
    if paths.len() <= keep {
        return Ok(0);
    }
    // Newest first by timestamp in the name ({unix}-{nanos}.json).
    paths.sort_by(|a, b| {
        let key = |p: &Path| -> (i64, u32) {
            p.file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| s.split_once('-'))
                .map(|(seconds, nanos)| (seconds.parse().unwrap_or(0), nanos.parse().unwrap_or(0)))
                .unwrap_or((0, 0))
        };
        key(b).cmp(&key(a))
    });
    let mut removed = 0;
    for old in paths.iter().skip(keep) {
        if fs::remove_file(old).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

/// UI/engine entry point: persist a finished fleet operation unless history is
/// switched off. Returns `Ok(None)` when disabled, so callers can ignore it.
pub fn record_fleet_op(
    enabled: bool,
    label: &str,
    hosts: &[String],
    completed: usize,
    failed: usize,
    cancelled: usize,
    outputs: &[(String, String)],
) -> Option<io::Result<PathBuf>> {
    if !enabled {
        return None;
    }
    let dir = fleet_history_dir()?;
    let entry = FleetOpHistoryEntry {
        timestamp_unix: now_unix(),
        op_label: label.to_string(),
        hosts: hosts.to_vec(),
        completed,
        failed,
        cancelled,
        outputs: outputs.to_vec(),
    };
    Some(record_entry(&dir, &entry))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(host: &str) -> FleetOpHistoryEntry {
        FleetOpHistoryEntry {
            timestamp_unix: 1_700_000_000,
            op_label: "restart-services".to_string(),
            hosts: vec![host.to_string()],
            completed: 1,
            failed: 0,
            cancelled: 0,
            outputs: vec![(host.to_string(), "systemctl restarted ok".to_string())],
        }
    }

    #[test]
    fn record_then_list_returns_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let mut old = sample("web1");
        old.timestamp_unix = 1_600_000_000;
        record_entry(dir.path(), &old).unwrap();
        let mut new = sample("web2");
        new.timestamp_unix = 1_700_000_100;
        record_entry(dir.path(), &new).unwrap();
        let listed = list_history(dir.path());
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].hosts, vec!["web2".to_string()]);
        assert_eq!(listed[1].hosts, vec!["web1".to_string()]);
    }

    #[test]
    fn persisted_outputs_are_redacted_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let mut entry = sample("db1");
        entry.outputs = vec![(
            "db1".to_string(),
            "connecting with password=hunter2token and token=abc123456789 done".to_string(),
        )];
        record_entry(dir.path(), &entry).unwrap();
        let listed = list_history(dir.path());
        assert_eq!(listed.len(), 1);
        let text = &listed[0].outputs[0].1;
        assert!(!text.contains("hunter2token"), "password leaked: {text}");
        assert!(!text.contains("abc123456789"), "token leaked: {text}");
    }

    #[test]
    fn excerpt_is_capped_after_redaction() {
        let long = "x".repeat(EXCERPT_CAP_CHARS + 50);
        let out = redacted_excerpt(&long);
        assert!(out.chars().count() <= EXCERPT_CAP_CHARS + 1);
        assert!(out.ends_with('…'));
    }

    #[test]
    fn prune_keeps_newest_and_reports_removed() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..5 {
            let mut e = sample(&format!("h{i}"));
            e.timestamp_unix = 1_700_000_000 + i;
            record_entry(dir.path(), &e).unwrap();
        }
        let removed = prune_history(dir.path(), 3).unwrap();
        assert_eq!(removed, 2);
        let listed = list_history(dir.path());
        assert_eq!(listed.len(), 3);
        assert_eq!(listed[0].hosts, vec!["h4".to_string()]);
    }

    #[cfg(unix)]
    #[test]
    fn history_directory_and_file_are_private_on_unix() {
        use std::os::unix::fs::PermissionsExt;

        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("private").join("ops-history");
        let path = record_entry(&dir, &sample("private-host")).unwrap();

        assert_eq!(
            fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    #[test]
    fn prune_orders_by_timestamp_before_nanosecond_suffix() {
        let dir = tempfile::tempdir().unwrap();
        let old = sample("older");
        let new = FleetOpHistoryEntry {
            timestamp_unix: old.timestamp_unix + 1,
            hosts: vec!["newer".to_string()],
            ..old.clone()
        };
        // Deliberately invert the nanosecond suffixes: the newer timestamp has
        // the smaller suffix. Retention must sort by seconds first.
        fs::write(
            dir.path().join("1700000000-999999999.json"),
            serde_json::to_vec(&old).unwrap(),
        )
        .unwrap();
        fs::write(
            dir.path().join("1700000001-000000001.json"),
            serde_json::to_vec(&new).unwrap(),
        )
        .unwrap();
        let mut oldest = old.clone();
        oldest.timestamp_unix -= 1;
        oldest.hosts = vec!["oldest".to_string()];
        fs::write(
            dir.path().join("1699999999-888888888.json"),
            serde_json::to_vec(&oldest).unwrap(),
        )
        .unwrap();

        assert_eq!(prune_history(dir.path(), 2).unwrap(), 1);
        let remaining = list_history(dir.path());
        assert_eq!(remaining.len(), 2);
        assert!(remaining
            .iter()
            .any(|entry| entry.hosts == vec!["newer".to_string()]));
        assert!(!remaining
            .iter()
            .any(|entry| entry.hosts == vec!["oldest".to_string()]));
    }

    #[test]
    fn disabled_flag_persists_nothing() {
        // record_fleet_op with enabled=false returns None without touching disk.
        assert!(record_fleet_op(false, "op", &["h".into()], 1, 0, 0, &[]).is_none());
    }

    #[test]
    fn corrupt_files_are_skipped_not_fatal() {
        let dir = tempfile::tempdir().unwrap();
        record_entry(dir.path(), &sample("ok")).unwrap();
        fs::write(dir.path().join("broken.json"), b"{not json").unwrap();
        let listed = list_history(dir.path());
        assert_eq!(listed.len(), 1);
    }
}
