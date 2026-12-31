//! Automated cross-platform workload & recovery qualification suite (#369 / #332).
//!
//! Executes deterministic, bounded qualification scenarios W1–W6 from
//! `docs/workload-matrix.md` and verifies invariants (no lost hosts, no duplicate
//! ledger keys, no corrupt JSON/TOML, fail-closed resume guards, clean recovery).

use std::borrow::Cow;
use std::collections::HashSet;
use std::net::SocketAddr;
use std::sync::{Arc, Once};
use std::time::{Duration, Instant};

use russh::keys::{Algorithm, PrivateKey};
use russh::server::{self, Auth, ChannelOpenHandle, Msg, Session};
use russh::{cipher, compression, kex, mac, Channel, ChannelId, Preferred, SshId};
use tokio::net::TcpListener;
use tokio::task::JoinSet;

use valkyriessh_core::config::vault::{FileVault, SecretStore};
use valkyriessh_core::config::{load_hosts, save_hosts};
use valkyriessh_core::ssh::client::{Host, HostEnvironment, HostSource};
use valkyriessh_core::ssh::session::SshSession;
use valkyriessh_core::ssh::transfer_history::{
    classify_integrity, fingerprint_ok, load_resume_ledger, mutate_resume_ledger, read,
    recheck_verdict, record, sha256_file, HistoryRecord, IntegrityState, LedgerOp, RecheckVerdict,
    RecordedState, MAX_CHECKSUM_BYTES,
};
use valkyriessh_core::ssh::transfer_queue::TransferDirection;

const QUAL_PASSWORD: &str = "workload-qual-pass";

fn isolate_home() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let home = tempfile::tempdir().expect("tempdir").keep();
        std::env::set_var("HOME", &home);
        std::env::set_var("USERPROFILE", &home);
        valkyriessh_core::utils::platform::set_home_override(home.clone());
        valkyriessh_core::utils::platform::set_config_dir_override(home.join("config"));
        std::env::remove_var("SSH_AUTH_SOCK");
        let (hk_tx, mut hk_rx) = tokio::sync::mpsc::channel(64);
        valkyriessh_core::ssh::host_key::register_prompter(hk_tx);
        std::thread::spawn(move || {
            while let Some(evt) = hk_rx.blocking_recv() {
                if let valkyriessh_core::event::CoreEvent::HostKeyVerificationRequired {
                    request_id,
                    ..
                } = evt
                {
                    let _ = valkyriessh_core::ssh::host_key::answer(
                        request_id,
                        valkyriessh_core::ssh::host_key::HostKeyDecision::TrustAndSave,
                    );
                }
            }
        });
    });
}

#[derive(Clone)]
struct QualServerHandler;

impl server::Handler for QualServerHandler {
    type Error = russh::Error;

    async fn auth_password(&mut self, _user: &str, password: &str) -> Result<Auth, Self::Error> {
        Ok(if password == QUAL_PASSWORD {
            Auth::Accept
        } else {
            Auth::reject()
        })
    }

    async fn channel_open_session(
        &mut self,
        _channel: Channel<Msg>,
        reply: ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        reply.accept().await;
        Ok(())
    }

    async fn exec_request(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let cmd = String::from_utf8_lossy(data);
        let out = format!("qual-ok:{}\n", cmd.trim());
        session.data(channel, out.into_bytes())?;
        session.exit_status_request(channel, 0)?;
        session.eof(channel)?;
        session.close(channel)
    }
}

async fn spawn_qual_server() -> SocketAddr {
    let host_key = PrivateKey::random(&mut russh::keys::key::safe_rng(), Algorithm::Ed25519)
        .expect("ed25519 host key");
    let config = Arc::new(server::Config {
        server_id: SshId::Standard("SSH-2.0-OpenSSH_9.9".into()),
        keys: vec![host_key],
        preferred: Preferred {
            kex: Cow::Borrowed(&[kex::CURVE25519]),
            key: Cow::Borrowed(&[Algorithm::Ed25519]),
            cipher: Cow::Borrowed(&[cipher::CHACHA20_POLY1305]),
            mac: Cow::Borrowed(&[mac::HMAC_SHA256]),
            compression: Cow::Borrowed(&[compression::NONE]),
            ..Preferred::default()
        },
        auth_rejection_time: Duration::ZERO,
        auth_rejection_time_initial: Some(Duration::ZERO),
        ..Default::default()
    });
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            let cfg = Arc::clone(&config);
            tokio::spawn(async move {
                let _ = server::run_stream(cfg, socket, QualServerHandler).await;
            });
        }
    });
    addr
}

/// W1: 300 saved hosts config save/load round-trip with groups, tags, favourites, and secrets stripped.
#[test]
fn w1_three_hundred_hosts_fleet_config_roundtrip() {
    isolate_home();
    let groups = ["prod-eu", "prod-us", "staging", "dev", "db", "edge"];
    let mut hosts = Vec::with_capacity(300);
    for i in 0..300usize {
        hosts.push(Host {
            name: format!("fleet-node-{i:03}"),
            hostname: format!("10.20.{}.{}", i / 250, (i % 250) + 1),
            user: "ops".to_string(),
            port: if i % 10 == 0 { 2222 } else { 22 },
            password: Some(format!("never-persist-{i}")),
            tags: vec![
                groups[i % groups.len()].to_string(),
                if i % 2 == 0 { "linux" } else { "container" }.to_string(),
            ],
            group: Some(groups[i % groups.len()].to_string()),
            favourite: i % 15 == 0,
            environment: if i % 3 == 0 {
                HostEnvironment::Production
            } else {
                HostEnvironment::Staging
            },
            source: HostSource::Manual,
            ..Host::default()
        });
    }

    let t_save = Instant::now();
    save_hosts(&hosts).expect("save 300 hosts");
    let save_ms = t_save.elapsed().as_millis();

    let t_load = Instant::now();
    let loaded = load_hosts().expect("load 300 hosts");
    let load_ms = t_load.elapsed().as_millis();

    assert_eq!(loaded.len(), 300, "all 300 hosts must survive roundtrip");
    assert_eq!(loaded.iter().filter(|h| h.favourite).count(), 20);
    assert!(
        loaded.iter().all(|h| h.password.is_none()),
        "passwords must never be persisted into hosts.toml"
    );
    assert!(
        save_ms < 5_000 && load_ms < 5_000,
        "W1 exceeded 5s budget: save={save_ms}ms load={load_ms}ms"
    );
    eprintln!("[W1] 300 hosts roundtrip: save={save_ms}ms load={load_ms}ms");
}

/// W2: 8 simultaneous SSH sessions executing commands concurrently alongside parallel ledger writes.
#[tokio::test]
async fn w2_concurrent_ssh_sessions_and_parallel_ledger_writes() {
    isolate_home();
    let addr = spawn_qual_server().await;
    let ledger_dir = tempfile::tempdir().expect("tempdir");
    let ledger_path = ledger_dir.path().join("sftp-resume-ledger.json");

    // Pin host key once so parallel connections don't race TOFU prompt ordering.
    let primer = Host {
        name: "qual-primer".to_string(),
        hostname: addr.ip().to_string(),
        user: "tester".to_string(),
        port: addr.port(),
        password: Some(QUAL_PASSWORD.to_string()),
        ..Host::default()
    };
    let s0 = SshSession::connect(&primer).await.expect("primer connect");
    s0.disconnect().await;

    let t0 = Instant::now();
    let mut set = JoinSet::new();
    for worker in 0..8usize {
        let lp = ledger_path.clone();
        set.spawn(async move {
            let host = Host {
                name: format!("qual-worker-{worker}"),
                hostname: addr.ip().to_string(),
                user: "tester".to_string(),
                port: addr.port(),
                password: Some(QUAL_PASSWORD.to_string()),
                ..Host::default()
            };
            let session = SshSession::connect(&host).await.expect("connect");
            let out = session
                .run_command(&format!("worker-{worker}"))
                .await
                .expect("exec");
            assert_eq!(out.trim(), format!("qual-ok:worker-{worker}"));

            let lp_clone = lp.clone();
            tokio::task::spawn_blocking(move || {
                mutate_resume_ledger(
                    &lp_clone,
                    &format!("qual-worker-{worker}"),
                    &[LedgerOp::Insert {
                        a: format!("/remote/file-{worker}.bin"),
                        b: format!("/local/file-{worker}.bin"),
                        held: 4096 * (worker as u64 + 1),
                        seen: 65536,
                        fp: Some(format!("{worker:064x}")),
                    }],
                )
            })
            .await
            .expect("join blocking")
            .expect("mutate ledger");

            session.disconnect().await;
            worker
        });
    }

    let mut completed = HashSet::new();
    while let Some(res) = set.join_next().await {
        completed.insert(res.expect("worker panicked"));
    }
    let elapsed_ms = t0.elapsed().as_millis();

    assert_eq!(completed.len(), 8);
    let ledger = load_resume_ledger(&ledger_path).expect("reload ledger");
    assert_eq!(
        ledger.hosts.len(),
        8,
        "all 8 worker namespaces must be preserved"
    );
    eprintln!("[W2] 8 concurrent SSH sessions + ledger writes: {elapsed_ms}ms");
}

/// W3: Deep nesting (depth 8), Unicode/CJK/emoji file names, zero-byte files, and checksum recheck.
#[test]
fn w3_deep_nesting_unicode_and_checksum_classification() {
    let root = tempfile::tempdir().expect("tempdir");
    let nested = root
        .path()
        .join("d1")
        .join("d2_日本語")
        .join("d3_café")
        .join("d4_über")
        .join("d5_space name")
        .join("d6")
        .join("d7")
        .join("d8_🚀_leaf");
    std::fs::create_dir_all(&nested).expect("create depth-8 unicode tree");

    let cases = [
        ("日本語_ログ.txt", b"hello unicode payload\n".as_slice()),
        ("🚀_release_notes.md", b"# Release Notes\n".as_slice()),
        ("empty_zero_byte.bin", b"".as_slice()),
        ("café über file.dat", b"0123456789abcdef".as_slice()),
    ];

    let t0 = Instant::now();
    for (filename, content) in cases {
        let path = nested.join(filename);
        std::fs::write(&path, content).expect("write fixture file");
        let path_str = path.to_string_lossy().to_string();

        let verdict =
            classify_integrity(TransferDirection::Download, "/remote/x", &path_str, Ok(()));
        assert_eq!(
            verdict,
            IntegrityState::Verified {
                bytes: content.len() as u64
            }
        );

        let digest = sha256_file(&path_str, MAX_CHECKSUM_BYTES);
        assert!(digest.is_some(), "hash should succeed for {filename}");
        assert_eq!(
            recheck_verdict(
                digest.as_deref(),
                sha256_file(&path_str, MAX_CHECKSUM_BYTES)
            ),
            RecheckVerdict::Match
        );

        // Mutating the file must immediately surface as Mismatch.
        let mut mutated = content.to_vec();
        mutated.push(b'!');
        std::fs::write(&path, &mutated).expect("mutate file");
        assert_eq!(
            recheck_verdict(
                digest.as_deref(),
                sha256_file(&path_str, MAX_CHECKSUM_BYTES)
            ),
            RecheckVerdict::Mismatch
        );
    }

    // A directory path must stay Unavailable, never falsely Verified.
    let dir_str = nested.to_string_lossy().to_string();
    assert_eq!(
        classify_integrity(TransferDirection::Download, "/remote/dir", &dir_str, Ok(())),
        IntegrityState::Unavailable
    );
    eprintln!(
        "[W3] depth-8 Unicode + zero-byte + tamper recheck: {}ms",
        t0.elapsed().as_millis()
    );
}

/// W4/W5: Interrupted transfer resume-guard recovery + corrupt journal line resilience across restart.
#[test]
fn w4_w5_interrupted_transfer_recovery_and_corrupt_journal_tolerance() {
    let dir = tempfile::tempdir().expect("tempdir");
    let ledger_path = dir.path().join("sftp-resume-ledger.json");
    let journal_path = dir.path().join("sftp-transfer-history.jsonl");
    let partial_path = dir.path().join("partial.bin");

    // Simulate a mid-transfer drop after 4096 bytes of an 8192-byte file.
    let partial_bytes = vec![0xA5u8; 4096];
    std::fs::write(&partial_path, &partial_bytes).expect("write partial");
    let prefix_fp = sha256_file(&partial_path.to_string_lossy(), MAX_CHECKSUM_BYTES)
        .expect("hash partial prefix");

    mutate_resume_ledger(
        &ledger_path,
        "prod-db-1",
        &[LedgerOp::Insert {
            a: "/var/backups/dump.sql.zst".to_string(),
            b: partial_path.to_string_lossy().to_string(),
            held: 4096,
            seen: 8192,
            fp: Some(prefix_fp.clone()),
        }],
    )
    .expect("persist partial ledger");

    // Simulated app restart: reload ledger from disk and verify guard decisions.
    let reloaded = load_resume_ledger(&ledger_path).expect("reload ledger");
    let entry = &reloaded.hosts["prod-db-1"][0];
    assert_eq!(entry.held, 4096);
    assert_eq!(entry.seen, 8192);
    assert!(
        fingerprint_ok(entry.fp.as_deref(), Some(&prefix_fp)),
        "matching prefix must allow guarded resume"
    );
    assert!(
        !fingerprint_ok(entry.fp.as_deref(), Some("deadbeef")),
        "changed remote prefix must fail closed"
    );
    assert!(
        !fingerprint_ok(None, Some(&prefix_fp)),
        "missing baseline fingerprint must fail closed"
    );

    // Simulate a crash leaving one truncated/corrupt JSONL line in the transfer history journal.
    std::fs::write(&journal_path, "{\"truncated_crash_line\":\n").expect("seed corrupt line");
    for idx in 1..=5u64 {
        let rec = HistoryRecord {
            ts_ms: 1_735_500_000_000 + idx as i64,
            session_id: 1,
            item_id: idx,
            label: format!("download dump-{idx}.zst"),
            direction: TransferDirection::Download,
            source: format!("/remote/dump-{idx}.zst"),
            target: partial_path.to_string_lossy().to_string(),
            state: RecordedState::Done,
            attempts: 1,
            last_error: None,
            integrity: IntegrityState::Verified { bytes: 4096 },
            checksum: Some(prefix_fp.clone()),
        };
        record(&journal_path, &rec).expect("append valid record");
    }

    let recovered = read(&journal_path).expect("read journal despite corrupt line");
    assert_eq!(
        recovered.len(),
        5,
        "all 5 valid records must survive alongside a truncated crash line"
    );
    eprintln!("[W4/W5] interrupted-transfer guard + corrupt journal recovery: PASS");
}

/// W6: Concurrent multi-thread contention on shared resume ledger + vault lock/unlock integrity.
#[test]
fn w6_concurrent_ledger_and_vault_contention() {
    let dir = tempfile::tempdir().expect("tempdir");
    let ledger_path = dir.path().join("sftp-resume-ledger.json");
    let vault_path = dir.path().join("vault.enc");

    let t0 = Instant::now();
    // 16 concurrent threads updating distinct keys in the same resume ledger file.
    std::thread::scope(|s| {
        for tid in 0..16usize {
            let lp = ledger_path.clone();
            s.spawn(move || {
                mutate_resume_ledger(
                    &lp,
                    "shared-host",
                    &[LedgerOp::Insert {
                        a: format!("/remote/item-{tid:02}.tar"),
                        b: format!("/local/item-{tid:02}.tar"),
                        held: 1024 * (tid as u64 + 1),
                        seen: 16384,
                        fp: Some(format!("{tid:064x}")),
                    }],
                )
                .expect("concurrent ledger mutation");
            });
        }
    });

    let ledger = load_resume_ledger(&ledger_path).expect("reload contended ledger");
    let entries = &ledger.hosts["shared-host"];
    assert_eq!(entries.len(), 16, "no concurrent ledger key may be lost");
    let unique_keys: HashSet<&str> = entries.iter().map(|e| e.a.as_str()).collect();
    assert_eq!(unique_keys.len(), 16, "no duplicate ledger keys allowed");

    // Vault roundtrip: create, store 25 secrets, lock, re-open, unlock, verify all 25.
    let mut vault = FileVault::load(vault_path.clone()).expect("load vault");
    vault
        .initialize("qual-master-pass")
        .expect("initialize vault");
    for i in 0..25usize {
        vault
            .store(&format!("host-{i:02}"), &format!("secret-value-{i:02}"))
            .expect("store secret");
    }
    vault.lock();

    let mut reopened = FileVault::load(vault_path).expect("reload vault");
    reopened
        .unlock("qual-master-pass")
        .expect("unlock reopened vault");
    for i in 0..25usize {
        assert_eq!(
            reopened.lookup(&format!("host-{i:02}")).expect("lookup"),
            Some(format!("secret-value-{i:02}"))
        );
    }
    eprintln!(
        "[W6] 16-way ledger contention + 25-secret vault reload: {}ms",
        t0.elapsed().as_millis()
    );
}
