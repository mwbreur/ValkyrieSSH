//! Automated SSH server interoperability and algorithm compatibility matrix (#368).
//!
//! Runs deterministic, isolated in-process `russh::server` fixtures representing
//! distinct server classes (modern OpenSSH, enterprise RSA-SHA2 + public-key auth,
//! Dropbear/appliance DH-group14 + AES-CTR, plus explicit negative cases for
//! disabled legacy algorithms and changed host keys). Runs in CI on Linux and
//! Windows without external servers or Docker.

use std::borrow::Cow;
use std::net::SocketAddr;
use std::sync::{Arc, Once};
use std::time::Duration;

use russh::keys::{Algorithm, HashAlg, PrivateKey, PublicKey};
use russh::server::{self, Auth, ChannelOpenHandle, Msg, Session, VerifiedPublicKey};
use russh::{cipher, compression, kex, mac, Channel, ChannelId, Preferred, SshId};
use tokio::net::TcpListener;

use valkyriessh_core::ssh::client::Host;
use valkyriessh_core::ssh::session::SshSession;

const PASSWORD: &str = "interop-matrix-pass";

fn isolate_home() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let home = tempfile::tempdir().expect("tempdir").keep();
        std::env::set_var("HOME", &home);
        std::env::set_var("USERPROFILE", &home);
        valkyriessh_core::utils::platform::set_home_override(home.clone());
        std::env::remove_var("SSH_AUTH_SOCK");
        let (hk_tx, mut hk_rx) = tokio::sync::mpsc::channel(32);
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
struct InteropHandler {
    accepted_pubkey: Option<PublicKey>,
    banner: &'static str,
}

impl server::Handler for InteropHandler {
    type Error = russh::Error;

    async fn auth_password(&mut self, _user: &str, password: &str) -> Result<Auth, Self::Error> {
        Ok(if password == PASSWORD {
            Auth::Accept
        } else {
            Auth::reject()
        })
    }

    async fn auth_publickey(
        &mut self,
        _user: &str,
        public_key: VerifiedPublicKey<'_>,
    ) -> Result<Auth, Self::Error> {
        Ok(match &self.accepted_pubkey {
            Some(expected) if expected == public_key.public_key => Auth::Accept,
            _ => Auth::reject(),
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
        _data: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let out = format!("interop-ok:{}\n", self.banner);
        session.data(channel, out.into_bytes())?;
        session.exit_status_request(channel, 0)?;
        session.eof(channel)?;
        session.close(channel)
    }
}

async fn spawn_profile_server(
    banner: &'static str,
    host_key: PrivateKey,
    preferred: Preferred,
    accepted_pubkey: Option<PublicKey>,
) -> SocketAddr {
    let mut config = server::Config::default();
    config.server_id = SshId::Standard(banner.to_string().into());
    config.keys = vec![host_key];
    config.preferred = preferred;
    config.auth_rejection_time = Duration::ZERO;
    config.auth_rejection_time_initial = Some(Duration::ZERO);
    let config = Arc::new(config);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let handler = InteropHandler {
        accepted_pubkey,
        banner,
    };
    tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            let cfg = Arc::clone(&config);
            let h = handler.clone();
            tokio::spawn(async move {
                let _ = server::run_stream(cfg, socket, h).await;
            });
        }
    });
    addr
}

fn make_host(
    name: &str,
    addr: SocketAddr,
    password: Option<&str>,
    key_path: Option<String>,
) -> Host {
    Host {
        name: name.to_string(),
        hostname: addr.ip().to_string(),
        user: "tester".to_string(),
        port: addr.port(),
        password: password.map(str::to_string),
        identity_file: key_path,
        ..Host::default()
    }
}

#[tokio::test]
async fn interop_modern_openssh_ed25519_password_and_exec() {
    isolate_home();
    let host_key = PrivateKey::random(&mut russh::keys::key::safe_rng(), Algorithm::Ed25519)
        .expect("ed25519 host key");
    let preferred = Preferred {
        kex: Cow::Borrowed(&[kex::CURVE25519]),
        key: Cow::Borrowed(&[Algorithm::Ed25519]),
        cipher: Cow::Borrowed(&[cipher::CHACHA20_POLY1305]),
        mac: Cow::Borrowed(&[mac::HMAC_SHA256]),
        compression: Cow::Borrowed(&[compression::NONE]),
        ..Preferred::default()
    };
    let addr = spawn_profile_server("SSH-2.0-OpenSSH_9.9", host_key, preferred, None).await;
    let host = make_host("interop-modern-openssh", addr, Some(PASSWORD), None);

    let session = SshSession::connect(&host)
        .await
        .expect("modern OpenSSH profile should connect");
    let out = session.run_command("echo hi").await.expect("exec");
    session.disconnect().await;
    assert_eq!(out.trim(), "interop-ok:SSH-2.0-OpenSSH_9.9");
}

#[tokio::test]
async fn interop_enterprise_rsa_sha2_pubkey_auth() {
    isolate_home();
    let host_key = PrivateKey::random(
        &mut russh::keys::key::safe_rng(),
        Algorithm::Rsa {
            hash: Some(HashAlg::Sha512),
        },
    )
    .expect("rsa host key");
    let client_key = PrivateKey::random(&mut russh::keys::key::safe_rng(), Algorithm::Ed25519)
        .expect("client ed25519 key");
    let key_dir = tempfile::tempdir().expect("tempdir");
    let key_path = key_dir.path().join("id_ed25519");
    let pem = client_key
        .to_openssh(russh::keys::ssh_key::LineEnding::LF)
        .expect("encode openssh key");
    std::fs::write(&key_path, pem.as_bytes()).expect("write client key");

    let preferred = Preferred {
        kex: Cow::Borrowed(&[kex::CURVE25519]),
        key: Cow::Borrowed(&[Algorithm::Rsa {
            hash: Some(HashAlg::Sha512),
        }]),
        cipher: Cow::Borrowed(&[cipher::AES_256_GCM]),
        mac: Cow::Borrowed(&[mac::HMAC_SHA512]),
        compression: Cow::Borrowed(&[compression::NONE]),
        ..Preferred::default()
    };
    let addr = spawn_profile_server(
        "SSH-2.0-OpenSSH_8.9",
        host_key,
        preferred,
        Some(client_key.public_key().clone()),
    )
    .await;
    let host = make_host(
        "interop-enterprise-rsa-pubkey",
        addr,
        None,
        Some(key_path.to_string_lossy().to_string()),
    );

    let session = SshSession::connect(&host)
        .await
        .expect("RSA-SHA2 + Ed25519 pubkey profile should connect");
    let out = session.run_command("id").await.expect("exec");
    session.disconnect().await;
    assert_eq!(out.trim(), "interop-ok:SSH-2.0-OpenSSH_8.9");
}

#[tokio::test]
async fn interop_appliance_dh_group14_aes256_ctr() {
    isolate_home();
    let host_key = PrivateKey::random(&mut russh::keys::key::safe_rng(), Algorithm::Ed25519)
        .expect("ed25519 host key");
    let preferred = Preferred {
        kex: Cow::Borrowed(&[kex::DH_G14_SHA256]),
        key: Cow::Borrowed(&[Algorithm::Ed25519]),
        cipher: Cow::Borrowed(&[cipher::AES_256_CTR]),
        mac: Cow::Borrowed(&[mac::HMAC_SHA256]),
        compression: Cow::Borrowed(&[compression::NONE]),
        ..Preferred::default()
    };
    let addr = spawn_profile_server("SSH-2.0-dropbear_2024.85", host_key, preferred, None).await;
    let host = make_host("interop-appliance-dropbear", addr, Some(PASSWORD), None);

    let session = SshSession::connect(&host)
        .await
        .expect("DH-group14 + AES-256-CTR profile should connect");
    let out = session.run_command("uname").await.expect("exec");
    session.disconnect().await;
    assert_eq!(out.trim(), "interop-ok:SSH-2.0-dropbear_2024.85");
}

#[tokio::test]
async fn interop_negative_unsupported_legacy_kex_fails_clearly() {
    isolate_home();
    let host_key = PrivateKey::random(&mut russh::keys::key::safe_rng(), Algorithm::Ed25519)
        .expect("ed25519 host key");
    let preferred = Preferred {
        // Weak legacy KEX intentionally disabled in ValkyrieSSH's client config.
        kex: Cow::Borrowed(&[kex::DH_G1_SHA1]),
        key: Cow::Borrowed(&[Algorithm::Ed25519]),
        cipher: Cow::Borrowed(&[cipher::AES_256_CTR]),
        mac: Cow::Borrowed(&[mac::HMAC_SHA256]),
        compression: Cow::Borrowed(&[compression::NONE]),
        ..Preferred::default()
    };
    let addr = spawn_profile_server("SSH-2.0-legacy-appliance", host_key, preferred, None).await;
    let host = make_host("interop-legacy-rejected", addr, Some(PASSWORD), None);

    let err = match SshSession::connect(&host).await {
        Ok(session) => {
            session.disconnect().await;
            panic!("disabled DH-group1-sha1 KEX must be refused");
        }
        Err(err) => err,
    };
    let msg = format!("{err:#}").to_ascii_lowercase();
    assert!(
        msg.contains("kex") || msg.contains("algorithm") || msg.contains("diffie-hellman"),
        "expected actionable algorithm-mismatch error, got: {msg}"
    );
}

#[tokio::test]
async fn interop_negative_changed_host_key_is_refused() {
    isolate_home();
    let key1 =
        PrivateKey::random(&mut russh::keys::key::safe_rng(), Algorithm::Ed25519).expect("key1");
    let key2 =
        PrivateKey::random(&mut russh::keys::key::safe_rng(), Algorithm::Ed25519).expect("key2");
    let preferred = Preferred {
        kex: Cow::Borrowed(&[kex::CURVE25519]),
        key: Cow::Borrowed(&[Algorithm::Ed25519]),
        cipher: Cow::Borrowed(&[cipher::CHACHA20_POLY1305]),
        mac: Cow::Borrowed(&[mac::HMAC_SHA256]),
        compression: Cow::Borrowed(&[compression::NONE]),
        ..Preferred::default()
    };

    // Bind a fixed port: first server pins key1 in isolated known_hosts.
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let mut cfg1 = server::Config::default();
    cfg1.keys = vec![key1];
    cfg1.preferred = preferred.clone();
    cfg1.auth_rejection_time = Duration::ZERO;
    cfg1.auth_rejection_time_initial = Some(Duration::ZERO);
    let cfg1 = Arc::new(cfg1);
    let mut cfg2 = server::Config::default();
    cfg2.keys = vec![key2];
    cfg2.preferred = preferred;
    cfg2.auth_rejection_time = Duration::ZERO;
    cfg2.auth_rejection_time_initial = Some(Duration::ZERO);
    let cfg2 = Arc::new(cfg2);
    tokio::spawn(async move {
        // First connection uses key1.
        if let Ok((sock, _)) = listener.accept().await {
            let h = InteropHandler {
                accepted_pubkey: None,
                banner: "SSH-2.0-OpenSSH_9.9",
            };
            let _ = server::run_stream(cfg1, sock, h).await;
        }
        // Second connection on the SAME host:port presents a different host key (key2).
        if let Ok((sock, _)) = listener.accept().await {
            let h = InteropHandler {
                accepted_pubkey: None,
                banner: "SSH-2.0-OpenSSH_9.9",
            };
            let _ = server::run_stream(cfg2, sock, h).await;
        }
    });

    let host = make_host("interop-changed-hostkey", addr, Some(PASSWORD), None);
    let first = SshSession::connect(&host)
        .await
        .expect("first connect should pin key1");
    first.disconnect().await;

    let err = match SshSession::connect(&host).await {
        Ok(session) => {
            session.disconnect().await;
            panic!("changed host key must be strictly refused");
        }
        Err(err) => err,
    };
    let msg = format!("{err:#}").to_ascii_lowercase();
    assert!(
        msg.contains("host key")
            || msg.contains("changed")
            || msg.contains("mismatch")
            || msg.contains("unknown"),
        "expected host-key mismatch error, got: {msg}"
    );
}
