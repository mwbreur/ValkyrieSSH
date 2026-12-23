//! Persistent SFTP transfer history (#293 slice 1 of the umbrella): an
//! append-only JSONL journal under the app config dir that survives restarts,
//! plus integrity classification that separates *verified*, *unavailable* and
//! *failed* states instead of collapsing them into one boolean. The journal is
//! metadata only — paths and byte counts, never payload bytes or credentials.
//! Bounded by [`MAX_RECORDS`]: when the cap is exceeded the oldest records are
//! dropped in the same atomic rewrite that appends the new one.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::ssh::transfer_queue::TransferDirection;

/// Newest records kept on disk; the append rewrites the tail when this is hit.
pub const MAX_RECORDS: usize = 500;

/// Terminal outcome journaled — mirrors the two states a queue item can reach
/// without further retries ([`crate::ssh::transfer_queue::TransferState`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecordedState {
    /// Finished successfully.
    Done,
    /// Cancelled by the user or exhausted its retry budget.
    Cancelled,
}

/// Integrity verdict for a journaled transfer. `Verified` means the *local*
/// side of the transfer exists and is non-empty at record time — an honest
/// size-level check; no cryptographic checksum is claimed here (the umbrella's
/// checksum tier remains open work).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", tag = "kind")]
pub enum IntegrityState {
    /// Local side present with a confirmed byte count.
    Verified { bytes: u64 },
    /// The local side could not be stat'd (missing, permission) — unverified,
    /// explicitly NOT failed.
    Unavailable,
    /// The transfer itself failed; [`HistoryRecord::last_error`] carries why.
    Failed,
}

/// One journaled terminal transfer outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryRecord {
    pub ts_ms: i64,
    pub session_id: u64,
    pub item_id: u64,
    pub label: String,
    pub direction: TransferDirection,
    /// Source path (remote for downloads, local for uploads).
    pub source: String,
    /// Destination path (local for downloads, remote for uploads).
    pub target: String,
    pub state: RecordedState,
    /// Attempts made; the retry budget context a reader needs.
    pub attempts: u32,
    pub last_error: Option<String>,
    pub integrity: IntegrityState,
}

/// Platform journal location: `<app config>/sftp-transfer-history.jsonl`.
pub fn history_file() -> Option<PathBuf> {
    crate::utils::platform::app_config_dir().map(|d| d.join("sftp-transfer-history.jsonl"))
}

/// Classify integrity from the outcome and the *local* side of the transfer.
/// Downloads land on `target`, uploads read from `source` — both are local
/// paths at record time, so one stat settles verified/unavailable.
pub fn classify_integrity(
    direction: TransferDirection,
    source: &str,
    target: &str,
    result: Result<(), String>,
) -> IntegrityState {
    if result.is_err() {
        return IntegrityState::Failed;
    }
    let local = match direction {
        TransferDirection::Download => target,
        TransferDirection::Upload => source,
    };
    match std::fs::metadata(local) {
        Ok(m) if m.len() > 0 => IntegrityState::Verified { bytes: m.len() },
        _ => IntegrityState::Unavailable,
    }
}

/// Append one record, rewriting the capped tail atomically (temp + rename), so
/// a crash mid-write leaves either the old journal or the new one — never a
/// half line. Existing malformed lines are kept verbatim in rewrites; readers
/// skip them with a warning ([#251]: never silent).
pub fn record(path: &Path, rec: &HistoryRecord) -> anyhow::Result<()> {
    let mut lines: Vec<String> = if path.exists() {
        std::fs::read_to_string(path)?
            .lines()
            .map(str::to_string)
            .collect()
    } else {
        Vec::new()
    };
    lines.push(serde_json::to_string(rec)?);
    if lines.len() > MAX_RECORDS {
        let drop = lines.len() - MAX_RECORDS;
        lines.drain(..drop);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("jsonl.tmp");
    std::fs::write(&tmp, lines.join("\n") + "\n")?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Read the journal oldest-first. Unparseable lines are warned and skipped —
/// one corrupt record must not hide the rest of the history.
pub fn read(path: &Path) -> anyhow::Result<Vec<HistoryRecord>> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = std::fs::read_to_string(path)?;
    let mut out = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        match serde_json::from_str::<HistoryRecord>(line) {
            Ok(rec) => out.push(rec),
            Err(e) => tracing::warn!(error = %e, "skipping malformed transfer-history line"),
        }
    }
    Ok(out)
}

/// Journal one terminal outcome with integrity classification. Journal-write
/// failures are warned in the rolling logs and never propagated (#251: a broken
/// journal must not fail the transfer path, but must stay visible).
pub fn journal_terminal(
    file: Option<&Path>,
    item: &crate::ssh::transfer_queue::QueueItem,
    outcome: crate::ssh::transfer_queue::TransferState,
    result: Result<(), String>,
) {
    let Some(path) = file else { return };
    let state = match outcome {
        crate::ssh::transfer_queue::TransferState::Done => RecordedState::Done,
        _ => RecordedState::Cancelled,
    };
    let integrity = classify_integrity(item.direction, &item.source, &item.target, result);
    let rec = HistoryRecord {
        ts_ms: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0),
        session_id: item.session_id,
        item_id: item.id,
        label: item.label.clone(),
        direction: item.direction,
        source: item.source.clone(),
        target: item.target.clone(),
        state,
        attempts: item.attempt,
        last_error: item.last_error.clone(),
        integrity,
    };
    if let Err(e) = record(path, &rec) {
        tracing::warn!(error = %e, "transfer-history journal write failed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(id: u64) -> HistoryRecord {
        HistoryRecord {
            ts_ms: 1_700_000_000_000,
            session_id: 1,
            item_id: id,
            label: format!("download /f{id}"),
            direction: TransferDirection::Download,
            source: "/remote/f".into(),
            target: "/tmp/local-f".into(),
            state: RecordedState::Done,
            attempts: 1,
            last_error: None,
            integrity: IntegrityState::Unavailable,
        }
    }

    #[test]
    fn record_read_roundtrip_preserves_fields() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sftp-transfer-history.jsonl");
        record(&path, &rec(7)).unwrap();
        record(&path, &rec(8)).unwrap();
        let recs = read(&path).unwrap();
        assert_eq!(recs.len(), 2);
        assert_eq!(recs[0].item_id, 7);
        assert_eq!(recs[1].label, "download /f8");
        assert_eq!(recs[1].direction, TransferDirection::Download);
    }

    #[test]
    fn cap_keeps_newest_tail() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("h.jsonl");
        for id in 0..(MAX_RECORDS as u64 + 25) {
            record(&path, &rec(id)).unwrap();
        }
        let recs = read(&path).unwrap();
        assert_eq!(recs.len(), MAX_RECORDS);
        assert_eq!(recs.last().unwrap().item_id, (MAX_RECORDS as u64 + 25) - 1);
    }

    #[test]
    fn malformed_line_is_skipped_not_fatal() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("h.jsonl");
        record(&path, &rec(1)).unwrap();
        std::fs::write(
            &path,
            format!("{}\nnot-json\n", serde_json::to_string(&rec(2)).unwrap()),
        )
        .unwrap();
        let recs = read(&path).unwrap();
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].item_id, 2);
    }

    #[test]
    fn integrity_failed_on_error_unavailable_when_missing() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("nope");
        let st = classify_integrity(
            TransferDirection::Download,
            "/r",
            missing.to_str().unwrap(),
            Ok(()),
        );
        assert_eq!(st, IntegrityState::Unavailable);
        let err = classify_integrity(TransferDirection::Upload, "/l", "/r", Err("boom".into()));
        assert_eq!(err, IntegrityState::Failed);
    }

    #[test]
    fn integrity_verified_counts_local_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let local = dir.path().join("out.bin");
        std::fs::write(&local, vec![0u8; 42]).unwrap();
        let st = classify_integrity(
            TransferDirection::Download,
            "/r",
            local.to_str().unwrap(),
            Ok(()),
        );
        assert_eq!(st, IntegrityState::Verified { bytes: 42 });
    }

    #[test]
    fn journal_terminal_records_exhausted_retry_as_cancelled_failed() {
        use crate::ssh::transfer_queue::{TransferQueue, TransferState};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("h.jsonl");
        let mut queue = TransferQueue::new();
        queue.enqueue(
            1,
            "download /big".to_string(),
            TransferDirection::Download,
            "/r/big".to_string(),
            "/l/big".to_string(),
        );
        let id = queue.activate_next(1).expect("first item dispatches");
        let outcome = queue.report(id, Err("network lost".into())); // attempt 1 < 3 → Failed
        assert_eq!(outcome, TransferState::Failed);
        queue.activate_next(1); // re-dispatch the pending failed item so it is Active again
        let outcome = queue.report(id, Err("network lost".into()));
        assert_eq!(outcome, TransferState::Failed); // second failure, budget left → stays Failed
        queue.activate_next(1);
        let outcome = queue.report(id, Err("gave up".into()));
        assert_eq!(outcome, TransferState::Cancelled); // budget exhausted
        let item = queue
            .items()
            .iter()
            .find(|i| i.id == id)
            .cloned()
            .expect("item remains");
        journal_terminal(Some(&path), &item, outcome, Err("gave up".into()));
        let recs = read(&path).unwrap();
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].state, RecordedState::Cancelled);
        assert_eq!(recs[0].attempts, 3);
        assert_eq!(recs[0].integrity, IntegrityState::Failed);
        assert_eq!(recs[0].last_error.as_deref(), Some("gave up"));
    }
}
