/// SSH client, session management, SFTP and metrics collection.
///
/// A native russh client powers metrics collection, SFTP, and the
/// multi-session terminal emulator and local port forwarding, plus Smart Server
/// Context with service discovery and Auto SSH Key Setup for secure authentication.
pub mod client;
pub mod containers;
pub mod discovery;
pub(crate) mod dynamic;
pub mod fleet;
/// Approved multi-host operations (#222 — F3 of #189): the only state-changing
/// fleet surface, with approval enforcement, risk-tagged confirmations and
/// cancellation that reports every host.
pub mod fleet_ops;
pub mod host_key;
pub mod identity;
pub mod jump;
pub mod key_setup;
mod known_hosts;
pub mod metrics;
pub mod password;
pub mod pool;
pub mod probe;
pub mod pty;
pub mod services;
pub mod session;
pub mod sftp;
pub mod sftp_sync;
/// Sudo password auto-fill (issue #59, phase 2): anchored PTY prompt detection
/// and one-shot masked credential injection behind double opt-in.
pub mod sudo_autofill;
pub mod systemd;
/// Persistent transfer history journal + integrity classification (#293 slice).
pub mod transfer_history;
pub mod transfer_queue;
pub mod tunnel;
