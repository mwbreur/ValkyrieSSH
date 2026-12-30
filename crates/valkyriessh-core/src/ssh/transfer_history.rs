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
use std::io::Write;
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
/// side of the transfer exists and is readable at any length at record time —
/// a zero-byte file counts (#328). The cryptographic tier lives beside it in
/// [`HistoryRecord::checksum`]: a SHA-256 of the local side, computed when the
/// file is small enough to hash at journal time, else null.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", tag = "kind")]
pub enum IntegrityState {
    /// Local side present and readable, with a confirmed byte count (zero included).
    Verified { bytes: u64 },
    /// The local side cannot be opened or statted (missing, unreadable) — unverified,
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
    // Openability, not a bare stat: any readable file counts, including the empty
    // ones (#328). A directory where a file belongs stays Unavailable.
    match std::fs::File::open(local) {
        Ok(f) => match f.metadata() {
            Ok(m) if !m.is_dir() => IntegrityState::Verified { bytes: m.len() },
            // A directory opens for reading on Linux but is not a file (#327).
            Ok(_) => IntegrityState::Unavailable,
            Err(_) => IntegrityState::Unavailable,
        },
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

/// SHA-256 of exact bytes, hex lowercase — the shared primitive for prefixes and
/// whole-file digests alike (#325).
pub fn sha256_bytes(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Streaming SHA-256 of a file's first `n` bytes — the resume identity fingerprint
/// (#325). None when the file cannot be opened; a short read hashes what arrived,
/// and a mismatched prefix then fails the guard.
pub fn sha256_prefix(path: &str, n: u64) -> Option<String> {
    use sha2::{Digest, Sha256};
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut left = n;
    loop {
        let want = usize::try_from(left.min(buf.len() as u64)).ok()?;
        if want == 0 {
            break;
        }
        let r = match std::io::Read::read(&mut file, &mut buf[..want]) {
            Ok(0) => break,
            Ok(r) => r,
            Err(_) => return None,
        };
        hasher.update(&buf[..r]);
        left -= r as u64;
        if left == 0 {
            break;
        }
    }
    Some(
        hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
    )
}

/// A resume's recorded fingerprint must exist and equal the freshly computed prefix
/// digest; anything else — a legacy record, an unreadable prefix, replaced content —
/// fails closed and the transfer restarts from zero (#325).
pub fn fingerprint_ok(recorded: Option<&str>, computed: Option<&str>) -> bool {
    match (recorded, computed) {
        (Some(r), Some(c)) => r.eq_ignore_ascii_case(c.trim()),
        _ => false,
    }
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
    let journal = lines.join("\n") + "\n";
    write_unique_atomic_file(path, journal.as_bytes(), "history journal")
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
    /// SHA-256 of the source's first `held` bytes at record time; None for legacy
    /// records and over-cap prefixes. A resume without a fingerprint fails closed (#325).
    #[serde(default)]
    pub fp: Option<String>,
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

/// Acquire an exclusive OS-level inter-process file lock beside `path` (#342).
/// Bounded wait prevents indefinite hangs; the OS kernel releases the lock
/// automatically if the holder exits or crashes.
fn acquire_ledger_lock(path: &Path) -> anyhow::Result<std::fs::File> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "ledger".to_string());
    let lock_path = path.with_file_name(format!("{stem}.lock"));
    let lock_file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&lock_path)?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        match lock_file.try_lock() {
            Ok(()) => return Ok(lock_file),
            Err(std::fs::TryLockError::WouldBlock) => {
                if std::time::Instant::now() >= deadline {
                    anyhow::bail!(
                        "timed out waiting for resume-ledger lock '{}'",
                        lock_path.display()
                    );
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(std::fs::TryLockError::Error(e)) => {
                return Err(anyhow::Error::new(e).context(format!(
                    "acquire resume-ledger lock '{}'",
                    lock_path.display()
                )));
            }
        }
    }
}

static LEDGER_IN_PROC_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Replace one host's entries and rewrite the ledger atomically (temp + rename), so a
/// crash mid-write leaves either the old file or the new one. Every other host's
/// namespace survives; entries are sorted so rewrites stay byte-stable.
pub fn save_resume_ledger(path: &Path, host: &str, entries: &[ResumeEntry]) -> anyhow::Result<()> {
    let _in_proc = LEDGER_IN_PROC_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let _os_lock = acquire_ledger_lock(path)?;
    let mut file = load_resume_ledger(path)?;
    let mut sorted = entries.to_vec();
    sorted.sort_by(|x, y| (&x.a, &x.b).cmp(&(&y.a, &y.b)));
    file.hosts.insert(host.to_string(), sorted);
    write_ledger_unique(path, &file)
}

/// One ledger mutation applied against the freshly read file (#326): writers touch
/// only their own keys, unrelated entries survive; the rewrite goes through a unique
/// temp name with bounded retries so simultaneous persistence never collides.
pub enum LedgerOp {
    Insert {
        a: String,
        b: String,
        held: u64,
        seen: u64,
        fp: Option<String>,
    },
    Remove {
        a: String,
        b: String,
    },
}

pub fn mutate_resume_ledger(path: &Path, host: &str, ops: &[LedgerOp]) -> anyhow::Result<()> {
    // Serialize read-modify-write both inside this process (Mutex) AND across
    // independent processes (OS-level file lock via File::try_lock, #342), so
    // concurrent GUI/TUI instances never overwrite each other's ledger updates.
    let _guard = LEDGER_IN_PROC_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let _os_lock = acquire_ledger_lock(path)?;
    let mut file = load_resume_ledger(path)?;
    let ns = file.hosts.entry(host.to_string()).or_default();
    for op in ops {
        match op {
            LedgerOp::Insert {
                a,
                b,
                held,
                seen,
                fp,
            } => {
                if let Some(pos) = ns.iter().position(|e| &e.a == a && &e.b == b) {
                    ns[pos] = ResumeEntry {
                        a: a.clone(),
                        b: b.clone(),
                        held: *held,
                        seen: *seen,
                        fp: fp.clone(),
                    };
                } else {
                    ns.push(ResumeEntry {
                        a: a.clone(),
                        b: b.clone(),
                        held: *held,
                        seen: *seen,
                        fp: fp.clone(),
                    });
                }
            }
            LedgerOp::Remove { a, b } => ns.retain(|e| !(e.a == *a && e.b == *b)),
        }
    }
    ns.sort_by(|x, y| (&x.a, &x.b).cmp(&(&y.a, &y.b)));
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    write_ledger_unique(path, &file)
}

/// Write a ledger temp file exclusively. A pre-existing file or symlink is a
/// collision and must not be opened, truncated, or removed by this attempt.
fn write_ledger_temp_exclusive(path: &Path, json: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    if let Err(error) = file.write_all(json) {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(error);
    }
    Ok(())
}

/// Unique temp name + exclusive creation + rename (#326): two writers never
/// collide on the temp path and a crash still lands on a whole-file boundary.
/// Bounded retries cover a transient or a pre-existing temp-name collision.
fn write_ledger_unique(path: &Path, file: &ResumeLedgerFile) -> anyhow::Result<()> {
    let json = serde_json::to_string(file)?;
    write_unique_atomic_file(path, json.as_bytes(), "resume ledger")
}

/// Atomically replace a target through a unique, exclusively created sibling
/// temp file. A pre-existing file or symlink is a collision: it is never opened,
/// truncated, or removed by this operation.
fn write_unique_atomic_file(path: &Path, bytes: &[u8], description: &str) -> anyhow::Result<()> {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "ledger".to_string());
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut last = None;
    for attempt in 0..3u8 {
        let tmp = path.with_file_name(format!(
            "{stem}.{}.{}-{attempt}.tmp",
            std::process::id(),
            nanos
        ));
        if let Err(error) = write_ledger_temp_exclusive(&tmp, bytes) {
            // A create_new collision does not grant ownership of the path.
            last = Some(error);
            continue;
        }
        match std::fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(error) => {
                let _ = std::fs::remove_file(&tmp);
                last = Some(error);
            }
        }
    }
    match last {
        Some(error) => Err(anyhow::anyhow!("{description} persistence failed: {error}")),
        None => Err(anyhow::anyhow!("{description} persistence failed")),
    }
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

    #[cfg(unix)]
    #[test]
    fn ledger_temp_write_does_not_follow_or_remove_existing_symlink() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().expect("tempdir");
        let sentinel = dir.path().join("sentinel");
        let temp = dir.path().join("ledger.tmp");
        std::fs::write(&sentinel, b"preserve").expect("write sentinel");
        symlink(&sentinel, &temp).expect("create temp symlink");

        assert!(write_ledger_temp_exclusive(&temp, b"replacement").is_err());
        assert_eq!(std::fs::read(&sentinel).expect("read sentinel"), b"preserve");
        assert!(
            std::fs::symlink_metadata(&temp)
                .expect("temp symlink remains")
                .file_type()
                .is_symlink()
        );
    }

    #[test]
    fn ledger_temp_write_creates_new_file_and_refuses_existing_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let temp = dir.path().join("ledger.tmp");
        write_ledger_temp_exclusive(&temp, b"first").expect("create temp");
        assert_eq!(std::fs::read(&temp).expect("read temp"), b"first");
        assert!(write_ledger_temp_exclusive(&temp, b"second").is_err());
        assert_eq!(std::fs::read(&temp).expect("read unchanged temp"), b"first");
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
            fp: None,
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

    #[test]
    fn multi_process_ledger_worker() {
        // Child worker invoked by `multi_process_ledger_writers_preserve_both_keys` (#342).
        let Ok(ledger_path) = std::env::var("VSK_LEDGER_TEST_PATH") else {
            return;
        };
        let worker = std::env::var("VSK_LEDGER_TEST_WORKER").unwrap_or_default();
        let path = PathBuf::from(ledger_path);
        for i in 0..8u64 {
            mutate_resume_ledger(
                &path,
                "web",
                &[LedgerOp::Insert {
                    a: format!("/r/{worker}-{i}"),
                    b: format!("/l/{worker}-{i}"),
                    held: i + 1,
                    seen: 100,
                    fp: Some(sha256_bytes(format!("{worker}-{i}").as_bytes())),
                }],
            )
            .expect("child mutate");
        }
        // Also exercise an insert/remove race on a worker-owned transient key.
        mutate_resume_ledger(
            &path,
            "web",
            &[LedgerOp::Remove {
                a: format!("/r/{worker}-0"),
                b: format!("/l/{worker}-0"),
            }],
        )
        .expect("child remove");
    }

    #[test]
    fn multi_process_ledger_writers_preserve_both_keys() {
        // Real multi-process contention test (#342 / W6): spawn two independent OS
        // processes mutating the same resume-ledger file concurrently and verify every
        // surviving key from both processes is preserved without lost updates.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sftp-resume-ledger.json");
        let exe = std::env::current_exe().expect("current test exe");
        let mut child_a = std::process::Command::new(&exe)
            .args([
                "--exact",
                "ssh::transfer_history::tests::multi_process_ledger_worker",
                "--nocapture",
            ])
            .env("VSK_LEDGER_TEST_PATH", &path)
            .env("VSK_LEDGER_TEST_WORKER", "procA")
            .spawn()
            .expect("spawn child A");
        let mut child_b = std::process::Command::new(&exe)
            .args([
                "--exact",
                "ssh::transfer_history::tests::multi_process_ledger_worker",
                "--nocapture",
            ])
            .env("VSK_LEDGER_TEST_PATH", &path)
            .env("VSK_LEDGER_TEST_WORKER", "procB")
            .spawn()
            .expect("spawn child B");
        assert!(child_a.wait().expect("wait A").success(), "child A failed");
        assert!(child_b.wait().expect("wait B").success(), "child B failed");
        let ledger = load_resume_ledger(&path).expect("load ledger");
        let ns = ledger.hosts.get("web").expect("web namespace");
        for worker in ["procA", "procB"] {
            assert!(
                !ns.iter().any(|e| e.a == format!("/r/{worker}-0")),
                "{worker}-0 removal must stick"
            );
            for i in 1..8u64 {
                assert!(
                    ns.iter().any(|e| e.a == format!("/r/{worker}-{i}")),
                    "missing surviving key /r/{worker}-{i} after concurrent multi-process writes"
                );
            }
        }
    }
}
