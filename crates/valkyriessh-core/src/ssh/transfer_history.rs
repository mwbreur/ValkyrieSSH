//! Persistent SFTP transfer history (#293 slice 1 of the umbrella): an
//! append-only JSONL journal under the app config dir that survives restarts,
//! plus integrity classification that separates *verified*, *unavailable* and
//! *failed* states instead of collapsing them into one boolean. The journal is
//! metadata only — paths and byte counts, never payload bytes or credentials.
//! Completed transfers additionally carry a best-effort SHA-256 of their local
//! side ([`HistoryRecord::checksum`]); [`recheck_verdict`] compares a later
//! hash against that baseline so a file changed after the transfer is caught.
//! Bounded by [`MAX_RECORDS`]: when the cap is exceeded the oldest records are
//! dropped in the same atomic rewrite that appends the new one.
//! The resume-ledger sidecar ([`resume_ledger_file`]) lives beside this journal (#293):
//! partial-transfer entries persist across restarts so the resume guards survive an
//! app close, namespaced by host name.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::ssh::transfer_queue::TransferDirection;

/// Newest records kept on disk; the append rewrites the tail when this is hit.
pub const MAX_RECORDS: usize = 500;

/// Largest local file hashed at journal time. Bounding the work keeps the
/// completion path quick; a larger file stays size-verified only (its
/// [`HistoryRecord::checksum`] stays null — an honest "not hashed", never a
/// silent pass).
pub const MAX_CHECKSUM_BYTES: u64 = 256 * 1024 * 1024;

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
/// side of the transfer exists and is readable at record time — including
/// zero-byte files; this is an honest size-level check. The cryptographic tier lives beside it in
/// [`HistoryRecord::checksum`]: a SHA-256 of the local side, computed when the
/// file is small enough to hash at journal time, else null.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", tag = "kind")]
pub enum IntegrityState {
    /// Local side exists and is readable, including a valid zero-byte file.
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
    /// SHA-256 hex (lowercase) of the local side at record time; null when the
    /// file was missing, unreadable or above [`MAX_CHECKSUM_BYTES`]. `serde(default)`
    /// keeps journals written before this tier readable.
    #[serde(default)]
    pub checksum: Option<String>,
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
        Ok(m) => IntegrityState::Verified { bytes: m.len() },
        Err(_) => IntegrityState::Unavailable,
    }
}

/// Streaming SHA-256 of a local file, hex lowercase. None when the file is
/// missing, unreadable or larger than `max_bytes` — the cap bounds the work on
/// the transfer-completion path; an unhashable file is reported as null, never
/// guessed.
pub fn sha256_file(path: &str, max_bytes: u64) -> Option<String> {
    use sha2::{Digest, Sha256};
    let mut file = std::fs::File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    if meta.len() > max_bytes {
        return None;
    }
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = match std::io::Read::read(&mut file, &mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => return None,
        };
        hasher.update(&buf[..n]);
    }
    let dg = hasher.finalize();
    Some(dg.iter().map(|b| format!("{b:02x}")).collect())
}

/// Verdict of re-hashing a journaled transfer against its recorded checksum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecheckVerdict {
    /// Current digest equals the recorded one — the local file is untouched
    /// since journaling.
    Match,
    /// Current digest differs — the local file changed after the transfer.
    Mismatch,
    /// The local file cannot be hashed now (missing, unreadable, over cap).
    Absent,
    /// Nothing was ever recorded for this transfer — no baseline to compare.
    NoBaseline,
}

/// Pure comparison: the stored baseline against a freshly computed digest.
/// Case-insensitive on both sides (hex casing is not meaning).
pub fn recheck_verdict(stored: Option<&str>, current: Option<String>) -> RecheckVerdict {
    let Some(stored) = stored.map(str::trim).filter(|s| !s.is_empty()) else {
        return RecheckVerdict::NoBaseline;
    };
    let Some(current) = current else {
        return RecheckVerdict::Absent;
    };
    if current.eq_ignore_ascii_case(stored) {
        RecheckVerdict::Match
    } else {
        RecheckVerdict::Mismatch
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

/// Platform ledger location: `<app config>/sftp-resume-ledger.json` — a JSON sidecar
/// beside the history journal (#293): partial-transfer entries persist so resume guards
/// survive an app restart. Metadata only, like the journal itself.
pub fn resume_ledger_file() -> Option<PathBuf> {
    crate::utils::platform::app_config_dir().map(|d| d.join("sftp-resume-ledger.json"))
}

/// One persisted ledger entry: path pair (a, b) → (bytes held locally, remote size seen then).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResumeEntry {
    pub a: String,
    pub b: String,
    pub held: u64,
    pub seen: u64,
}

/// The whole ledger file: host name → that host's entries. Namespaced by host so a
/// partial for one host never guards another host's same-path file (#293 acceptance).
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ResumeLedgerFile {
    #[serde(default)]
    pub hosts: HashMap<String, Vec<ResumeEntry>>,
}

/// Read the ledger. A missing file reads empty (a first run); a malformed one warns
/// and reads empty — never fatal, mirroring the journal's tolerance (#251).
pub fn load_resume_ledger(path: &Path) -> anyhow::Result<ResumeLedgerFile> {
    if !path.exists() {
        return Ok(ResumeLedgerFile::default());
    }
    let text = std::fs::read_to_string(path)?;
    match serde_json::from_str::<ResumeLedgerFile>(&text) {
        Ok(file) => Ok(file),
        Err(e) => {
            tracing::warn!(error = %e, "resume-ledger file unreadable; starting empty");
            Ok(ResumeLedgerFile::default())
        }
    }
}

/// Replace one host's entries and rewrite the ledger atomically (temp + rename), so a
/// crash mid-write leaves either the old file or the new one. Every other host's
/// namespace survives; entries are sorted so rewrites stay byte-stable.
pub fn save_resume_ledger(path: &Path, host: &str, entries: &[ResumeEntry]) -> anyhow::Result<()> {
    let mut file = load_resume_ledger(path)?;
    let mut sorted = entries.to_vec();
    sorted.sort_by(|x, y| (&x.a, &x.b).cmp(&(&y.a, &y.b)));
    file.hosts.insert(host.to_string(), sorted);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string(&file)?)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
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
    // Checksum tier: hash the local side of a successful transfer when it is
    // small enough; best-effort — a null stays null and is never dressed up.
    let checksum =
        if state == RecordedState::Done && matches!(integrity, IntegrityState::Verified { .. }) {
            let local = match item.direction {
                crate::ssh::transfer_queue::TransferDirection::Download => &item.target,
                crate::ssh::transfer_queue::TransferDirection::Upload => &item.source,
            };
            sha256_file(local, MAX_CHECKSUM_BYTES)
        } else {
            None
        };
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
        checksum,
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
            checksum: None,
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
    fn integrity_verified_accepts_existing_zero_byte_file() {
        let dir = tempfile::tempdir().unwrap();
        let local = dir.path().join("empty.bin");
        std::fs::write(&local, b"").unwrap();
        let st = classify_integrity(
            TransferDirection::Download,
            "/r",
            local.to_str().unwrap(),
            Ok(()),
        );
        assert_eq!(st, IntegrityState::Verified { bytes: 0 });
        assert_eq!(
            sha256_file(local.to_str().unwrap(), MAX_CHECKSUM_BYTES).as_deref(),
            Some("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
        );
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

    #[test]
    fn sha256_file_matches_known_vector_and_respects_cap() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("abc.bin");
        std::fs::write(&path, b"abc").unwrap();
        assert_eq!(
            sha256_file(path.to_str().unwrap(), MAX_CHECKSUM_BYTES).as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
        // Over the cap: an honest null, never a guessed digest.
        assert_eq!(sha256_file(path.to_str().unwrap(), 2), None);
        // Missing file: null too.
        assert_eq!(
            sha256_file(
                dir.path().join("nope").to_str().unwrap(),
                MAX_CHECKSUM_BYTES
            ),
            None
        );
    }

    #[test]
    fn journal_terminal_hashes_the_local_side_of_a_done_verified_transfer() {
        use crate::ssh::transfer_queue::TransferQueue;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("h.jsonl");
        let local = dir.path().join("out.bin");
        std::fs::write(&local, b"abc").unwrap();
        let mut queue = TransferQueue::new();
        queue.enqueue(
            1,
            "download /f".to_string(),
            TransferDirection::Download,
            "/r/f".to_string(),
            local.to_str().unwrap().to_string(),
        );
        let id = queue.activate_next(1).expect("first item dispatches");
        let outcome = queue.report(id, Ok(())); // attempt 1 done → Done
        let item = queue
            .items()
            .iter()
            .find(|i| i.id == id)
            .cloned()
            .expect("item remains");
        journal_terminal(Some(&path), &item, outcome, Ok(()));
        let recs = read(&path).unwrap();
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].state, RecordedState::Done);
        assert_eq!(
            recs[0].checksum.as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
    }

    #[test]
    fn pre_tier_journals_without_checksum_stay_readable() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("h.jsonl");
        // A journal line written before the checksum tier existed.
        let legacy = r#"{"ts_ms":1,"session_id":1,"item_id":9,"label":"old","direction":"download","source":"/r","target":"/l","state":"done","attempts":1,"last_error":null,"integrity":{"kind":"verified","bytes":5}}"#;
        std::fs::write(&path, format!("{legacy}\n")).unwrap();
        let recs = read(&path).unwrap();
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].checksum, None);
    }

    #[test]
    fn recheck_verdict_covers_all_four_states() {
        assert_eq!(
            recheck_verdict(None, Some("ab".into())),
            RecheckVerdict::NoBaseline
        );
        assert_eq!(
            recheck_verdict(Some("  "), Some("ab".into())),
            RecheckVerdict::NoBaseline
        );
        assert_eq!(recheck_verdict(Some("ab"), None), RecheckVerdict::Absent);
        assert_eq!(
            recheck_verdict(Some("AB"), Some("ab".into())),
            RecheckVerdict::Match
        );
        assert_eq!(
            recheck_verdict(Some("ab"), Some("cd".into())),
            RecheckVerdict::Mismatch
        );
    }

    fn entry(a: &str, b: &str, held: u64, seen: u64) -> ResumeEntry {
        ResumeEntry {
            a: a.into(),
            b: b.into(),
            held,
            seen,
        }
    }

    #[test]
    fn resume_ledger_roundtrip_survives_a_simulated_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sftp-resume-ledger.json");
        save_resume_ledger(&path, "web", &[entry("/r/big", "/l/big", 40_000, 100_000)]).unwrap();
        // The restart: a fresh process reads only the file.
        let ledger = load_resume_ledger(&path).unwrap();
        assert_eq!(
            ledger.hosts.get("web").expect("namespace kept"),
            &vec![entry("/r/big", "/l/big", 40_000, 100_000)]
        );
    }

    #[test]
    fn saving_one_host_keeps_every_other_namespace() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ledger.json");
        save_resume_ledger(&path, "alpha", &[entry("/r/a", "/l/a", 10, 20)]).unwrap();
        save_resume_ledger(&path, "beta", &[entry("/r/b", "/l/b", 30, 40)]).unwrap();
        // alpha re-records with one entry: replaced, not appended; beta untouched.
        save_resume_ledger(&path, "alpha", &[entry("/r/a2", "/l/a2", 50, 60)]).unwrap();
        let ledger = load_resume_ledger(&path).unwrap();
        assert_eq!(
            ledger.hosts.get("alpha").unwrap(),
            &vec![entry("/r/a2", "/l/a2", 50, 60)]
        );
        assert_eq!(
            ledger.hosts.get("beta").unwrap(),
            &vec![entry("/r/b", "/l/b", 30, 40)]
        );
    }

    #[test]
    fn a_missing_or_malformed_ledger_reads_empty_and_heals_on_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ledger.json");
        assert!(load_resume_ledger(&path).unwrap().hosts.is_empty());
        std::fs::write(&path, "{ not json").unwrap();
        assert!(load_resume_ledger(&path).unwrap().hosts.is_empty());
        save_resume_ledger(&path, "web", &[entry("/r/f", "/l/f", 1, 2)]).unwrap();
        assert_eq!(
            load_resume_ledger(&path).unwrap().hosts.get("web").unwrap(),
            &vec![entry("/r/f", "/l/f", 1, 2)]
        );
    }
}
