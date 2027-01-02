//! In-app update checker.
//!
//! On startup ValkyrieSSH queries the GitHub Releases API for the latest version.
//! Depending on how the binary was installed it can either self-replace the
//! executable (manual / `install.sh` installs on Linux and macOS) or show the
//! package-manager command the user should run instead.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use anyhow::{Context, Result};
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use flate2::read::GzDecoder;
use semver::Version;
use sha2::{Digest, Sha256};
use tar::Archive;

/// GitHub repository that hosts ValkyrieSSH releases.
const REPO: &str = "mwbreur/ValkyrieSSH";
/// Connect timeout for updater HTTP requests (#366).
const HTTP_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Total timeout for small JSON/text metadata requests (release check, SHA256SUMS).
const HTTP_API_TIMEOUT: Duration = Duration::from_secs(15);
/// Total timeout for streaming a release archive download (#366).
const HTTP_DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(180);
/// Maximum compressed release archive download size (128 MiB, #366).
const MAX_ARCHIVE_BYTES: u64 = 128 * 1024 * 1024;
/// Maximum uncompressed `valkyriessh` binary size extracted from an archive (256 MiB, #366).
const MAX_BINARY_BYTES: u64 = 256 * 1024 * 1024;
/// Maximum checksum manifest size (256 KiB, #366).
const MAX_MANIFEST_BYTES: u64 = 256 * 1024;
/// Target triple this binary was built for (provided by `build.rs`).
const BUILD_TARGET: &str = env!("BUILD_TARGET");

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

// ---------------------------------------------------------------------------
// Install method
// ---------------------------------------------------------------------------

/// How the running binary was installed. Determines whether an in-app
/// self-update is possible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallMethod {
    /// `install.sh` or a manually placed binary — eligible for self-update.
    Manual,
    Homebrew,
    Cargo,
    /// Nix profile install of the TUI package (`valkyriessh`, root flake).
    Nix,
    /// Nix profile install of the GUI package (`valkyruessh-gui`, `packaging/` flake).
    NixGui,
}

impl InstallMethod {
    /// Detects the install method of the currently running executable.
    pub fn detect() -> Self {
        match std::env::current_exe() {
            Ok(path) => Self::from_path(&path),
            Err(_) => Self::Manual,
        }
    }

    /// Classifies an executable path by well-known install locations.
    fn from_path(path: &Path) -> Self {
        let p = path.to_string_lossy();
        if p.contains("/nix/store/") {
            // Nix store paths are `<pname>-<version>` prefixed: the GUI package's
            // pname is `valkyriessh-gui`, the TUI's plain `valkyriessh` — the two
            // need different `nix profile upgrade` names.
            if p.contains("valkyriessh-gui") {
                Self::NixGui
            } else {
                Self::Nix
            }
        } else if p.contains("/Cellar/") || p.contains("/homebrew/") {
            Self::Homebrew
        } else if p.contains("/.cargo/") {
            Self::Cargo
        } else {
            Self::Manual
        }
    }

    /// Command the user runs to upgrade through this install method.
    /// `None` means no package-manager command is offered: for [`InstallMethod::Manual`]
    /// that is because the app can self-update, otherwise (Homebrew) there is simply no
    /// supported upgrade path and the UI falls back to showing the release page.
    pub fn upgrade_command(self) -> Option<&'static str> {
        match self {
            Self::Manual => None,
            // No formula or cask is published for ValkyrieSSH or omnyssh on
            // formulae.brew.sh (both 404), so any `brew upgrade` name we could
            // print would fail. Return None and let the UI show the release URL
            // until a formula actually exists (#103).
            Self::Homebrew => None,
            Self::Cargo => Some("cargo install valkyriessh --force"),
            Self::Nix => Some("nix profile upgrade valkyriessh"),
            Self::NixGui => Some("nix profile upgrade valkyruessh-gui"),
        }
    }
}

// ---------------------------------------------------------------------------
// Update info
// ---------------------------------------------------------------------------

/// A newer release discovered by [`check`].
#[derive(Debug, Clone)]
pub struct UpdateInfo {
    /// Version this binary reports (without a leading `v`).
    pub current: String,
    /// Latest released version (without a leading `v`).
    pub latest: String,
    /// Git tag of the latest release (e.g. `v1.0.2`).
    pub tag: String,
    /// How this binary was installed.
    pub method: InstallMethod,
    /// Whether the app can download and install this update itself.
    pub can_self_update: bool,
}

impl UpdateInfo {
    /// URL of the release page, shown when the app cannot self-update.
    pub fn release_url(&self) -> String {
        format!("https://github.com/{REPO}/releases/tag/{}", self.tag)
    }
}

// ---------------------------------------------------------------------------
// Version check
// ---------------------------------------------------------------------------

/// Queries GitHub for the latest release. `Ok(None)` means the running version
/// is already the newest; a failed check yields `Err` so callers can tell
/// "check failed" apart from "no update" and surface it (issue #251) instead
/// of masking network errors as up-to-date. The error never disrupts startup —
/// callers decide how (and whether) to report it.
pub async fn check() -> Result<Option<UpdateInfo>> {
    let current = env!("CARGO_PKG_VERSION");
    let release = fetch_latest_release().await?;
    let validated = match validate_release_metadata(
        current,
        None,
        &release,
        Utc::now(),
        UpdatePolicy::default(),
    ) {
        Ok(ver) => ver,
        Err(
            UpdateRejection::DowngradeOrReplay { .. } | UpdateRejection::NotStableRelease { .. },
        ) => {
            return Ok(None);
        }
        Err(err) => return Err(err.into()),
    };

    let method = InstallMethod::detect();
    Ok(Some(UpdateInfo {
        current: current.to_string(),
        latest: validated.to_string(),
        tag: release.tag_name,
        method,
        can_self_update: method == InstallMethod::Manual
            && cfg!(any(target_os = "linux", target_os = "macos"))
            && binary_is_replaceable(),
    }))
}

/// Returns `true` when `latest` is a strictly greater semver than `current`.
/// An unparseable version yields `false` — never nag on bad data.
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (Version::parse(latest), Version::parse(current)) {
        (Ok(l), Ok(c)) => l > c,
        _ => false,
    }
}

/// Maximum allowed future clock skew on release `published_at` timestamps (24h, #372).
const MAX_FUTURE_SKEW_SECS: i64 = 24 * 60 * 60;

/// Typed rejection reasons returned by [`validate_release_metadata`] (#372).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UpdateRejection {
    #[error("release tag '{tag}' is not a valid semver version")]
    InvalidVersion { tag: String },
    #[error("release '{tag}' is a draft or prerelease and is not eligible on the stable channel")]
    NotStableRelease { tag: String },
    #[error("refusing downgrade or replay: candidate {candidate} is not newer than floor {floor}")]
    DowngradeOrReplay { candidate: String, floor: String },
    #[error("release metadata timestamp '{timestamp}' is invalid")]
    MalformedTimestamp { timestamp: String },
    #[error("release metadata timestamp is too far in the future (clock skew > 24h)")]
    FutureTimestamp,
    #[error("release metadata is stale (published more than {max_age_days} days ago)")]
    StaleMetadata { max_age_days: i64 },
}

/// Policy bounds for validating release metadata freshness and ordering (#372).
#[derive(Debug, Clone, Copy)]
pub struct UpdatePolicy {
    /// Maximum allowed age of `published_at` relative to `now_utc`. `None` disables
    /// the staleness ceiling (default for stable GitHub Releases where a release may
    /// legitimately remain the latest for months without being stale).
    pub max_age_days: Option<i64>,
    /// Maximum tolerated future clock skew in seconds.
    pub max_future_skew_secs: i64,
}

impl Default for UpdatePolicy {
    fn default() -> Self {
        Self {
            max_age_days: None,
            max_future_skew_secs: MAX_FUTURE_SKEW_SECS,
        }
    }
}

/// Minimal subset of the GitHub release JSON payload (#372).
#[derive(Debug, Clone, serde::Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    published_at: Option<String>,
}

/// Validates release metadata against strict monotonic upgrade rules (no
/// downgrades or same-version replays), stable-channel eligibility, and
/// timestamp sanity/freshness (#372).
fn validate_release_metadata(
    current: &str,
    high_water_mark: Option<&str>,
    release: &GithubRelease,
    now_utc: DateTime<Utc>,
    policy: UpdatePolicy,
) -> std::result::Result<Version, UpdateRejection> {
    if release.draft || release.prerelease {
        return Err(UpdateRejection::NotStableRelease {
            tag: release.tag_name.clone(),
        });
    }

    let latest_str = release.tag_name.trim().trim_start_matches('v');
    let candidate = Version::parse(latest_str).map_err(|_| UpdateRejection::InvalidVersion {
        tag: release.tag_name.clone(),
    })?;
    let current_ver = Version::parse(current).map_err(|_| UpdateRejection::InvalidVersion {
        tag: current.to_string(),
    })?;

    // Compute strict monotonic floor: max(current, high_water_mark).
    let mut floor = current_ver;
    if let Some(hwm) = high_water_mark {
        if let Ok(hwm_ver) = Version::parse(hwm.trim().trim_start_matches('v')) {
            if hwm_ver > floor {
                floor = hwm_ver;
            }
        }
    }

    if candidate <= floor {
        return Err(UpdateRejection::DowngradeOrReplay {
            candidate: candidate.to_string(),
            floor: floor.to_string(),
        });
    }

    if let Some(ts) = release.published_at.as_deref() {
        let published = DateTime::parse_from_rfc3339(ts)
            .map(|dt| dt.with_timezone(&Utc))
            .map_err(|_| UpdateRejection::MalformedTimestamp {
                timestamp: ts.to_string(),
            })?;
        let skew_limit = now_utc + ChronoDuration::seconds(policy.max_future_skew_secs);
        if published > skew_limit {
            return Err(UpdateRejection::FutureTimestamp);
        }
        if let Some(max_days) = policy.max_age_days {
            let oldest_allowed = now_utc - ChronoDuration::days(max_days);
            if published < oldest_allowed {
                return Err(UpdateRejection::StaleMetadata {
                    max_age_days: max_days,
                });
            }
        }
    }

    Ok(candidate)
}

/// Fetches the latest (non-prerelease) GitHub release metadata.
async fn fetch_latest_release() -> Result<GithubRelease> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let release: GithubRelease = http_client()?
        .get(&url)
        .send()
        .await
        .context("release request failed")?
        .error_for_status()
        .context("release request returned an error status")?
        .json()
        .await
        .context("failed to decode release JSON")?;
    Ok(release)
}

// ---------------------------------------------------------------------------
// Self-update
// ---------------------------------------------------------------------------

/// Downloads the release archive for [`BUILD_TARGET`] into a bounded temporary
/// file, verifies its SHA-256 against the platform-specific release checksum
/// manifest, extracts the binary with an explicit uncompressed-size ceiling,
/// and replaces the running executable (#366).
///
/// Only valid when [`UpdateInfo::can_self_update`] is `true`.
pub async fn perform_update(info: &UpdateInfo) -> Result<()> {
    // Enforce strict monotonic upgrade before touching the network (#372):
    // automatic in-app downgrades and same-version replays are never allowed.
    if !is_newer(&info.latest, &info.current) {
        anyhow::bail!(
            "refusing non-upgrade update request: target {} is not newer than current {}",
            info.latest,
            info.current
        );
    }

    let archive_name = format!("valkyriessh-{BUILD_TARGET}.tar.gz");
    let base = format!("https://github.com/{REPO}/releases/download/{}", info.tag);
    let api_client = http_client_with_timeout(HTTP_API_TIMEOUT)?;
    let download_client = http_client_with_timeout(HTTP_DOWNLOAD_TIMEOUT)?;

    let (archive_file, actual_sha256) = download_to_temp_file(
        &download_client,
        &format!("{base}/{archive_name}"),
        &std::env::temp_dir(),
        MAX_ARCHIVE_BYTES,
    )
    .await
    .context("failed to download release archive")?;

    let checksum_manifest = checksum_manifest_for_target(BUILD_TARGET);
    let sums = download_text_bounded(
        &api_client,
        &format!("{base}/{checksum_manifest}"),
        MAX_MANIFEST_BYTES,
    )
    .await
    .with_context(|| format!("failed to download {checksum_manifest}"))?;

    verify_checksum_digest(&actual_sha256, &sums, &archive_name)?;

    let file = std::fs::File::open(archive_file.path())
        .with_context(|| format!("failed to reopen {}", archive_file.path().display()))?;
    let binary = extract_binary_from_reader(file, MAX_BINARY_BYTES)
        .context("failed to extract binary from archive")?;
    drop(archive_file);

    install_binary(&binary).context("failed to replace the running executable")?;
    Ok(())
}

/// Builds the shared HTTP client for metadata API requests. GitHub requires a `User-Agent` header.
fn http_client() -> Result<reqwest::Client> {
    http_client_with_timeout(HTTP_API_TIMEOUT)
}

fn http_client_with_timeout(timeout: Duration) -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent(concat!("valkyriessh/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(HTTP_CONNECT_TIMEOUT)
        .timeout(timeout)
        .build()
        .context("failed to build HTTP client")
}

/// RAII guard for a temp file exclusively created by this updater invocation.
/// Drops (removes) only the file it created, guaranteeing zero leftover temp files on error.
struct TempFileGuard {
    path: PathBuf,
}

impl TempFileGuard {
    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn create_exclusive_temp_file(dir: &Path, prefix: &str) -> Result<(std::fs::File, TempFileGuard)> {
    let pid = std::process::id();
    for _ in 0..32 {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let candidate = dir.join(format!("{prefix}-{pid}-{seq}"));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => return Ok((file, TempFileGuard { path: candidate })),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => {
                return Err(err).with_context(|| {
                    format!("could not create temp file {}", candidate.display())
                });
            }
        }
    }
    anyhow::bail!("could not allocate unique temp file in {}", dir.display())
}

/// Streams a remote archive directly to an exclusively created temp file while
/// enforcing `max_bytes` (both on declared `Content-Length` and actual streamed
/// bytes) and computing its SHA-256 digest on the fly (#366).
async fn download_to_temp_file(
    client: &reqwest::Client,
    url: &str,
    temp_dir: &Path,
    max_bytes: u64,
) -> Result<(TempFileGuard, String)> {
    let mut response = client.get(url).send().await?.error_for_status()?;
    if let Some(len) = response.content_length() {
        if len > max_bytes {
            anyhow::bail!(
                "download rejected: Content-Length {len} bytes exceeds limit of {max_bytes} bytes"
            );
        }
    }

    let (mut file, guard) = create_exclusive_temp_file(temp_dir, ".valkyriessh-archive")?;
    let mut hasher = Sha256::new();
    let mut total: u64 = 0;

    while let Some(chunk) = response.chunk().await? {
        total = total.saturating_add(chunk.len() as u64);
        if total > max_bytes {
            anyhow::bail!("download exceeded maximum size of {max_bytes} bytes");
        }
        file.write_all(&chunk).with_context(|| {
            format!("failed writing archive chunk to {}", guard.path().display())
        })?;
        hasher.update(&chunk);
    }
    file.flush()
        .with_context(|| format!("failed flushing {}", guard.path().display()))?;
    drop(file);

    let digest: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok((guard, digest))
}

/// Streams a text response (such as `SHA256SUMS`) with a strict byte ceiling (#366).
async fn download_text_bounded(
    client: &reqwest::Client,
    url: &str,
    max_bytes: u64,
) -> Result<String> {
    let mut response = client.get(url).send().await?.error_for_status()?;
    if let Some(len) = response.content_length() {
        if len > max_bytes {
            anyhow::bail!(
                "manifest rejected: Content-Length {len} bytes exceeds limit of {max_bytes} bytes"
            );
        }
    }

    let mut buf = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if (buf.len() as u64).saturating_add(chunk.len() as u64) > max_bytes {
            anyhow::bail!("manifest exceeded maximum size of {max_bytes} bytes");
        }
        buf.extend_from_slice(&chunk);
    }
    String::from_utf8(buf).context("checksum manifest is not valid UTF-8")
}

/// Checksum manifest published by the workflow for this target.
fn checksum_manifest_for_target(target: &str) -> &'static str {
    if target.ends_with("-apple-darwin") {
        "SHA256SUMS-macos"
    } else {
        "SHA256SUMS"
    }
}

/// Verifies a pre-computed lowercase hex SHA-256 digest against `SHA256SUMS`.
fn verify_checksum_digest(actual_hex: &str, sums: &str, archive_name: &str) -> Result<()> {
    let expected = sums
        .lines()
        .find_map(|line| {
            let (hash, name) = line.split_once("  ")?;
            (name.trim() == archive_name).then(|| hash.trim().to_lowercase())
        })
        .with_context(|| format!("no checksum entry for {archive_name}"))?;

    if actual_hex != expected {
        anyhow::bail!("checksum mismatch: expected {expected}, got {actual_hex}");
    }
    Ok(())
}

/// Verifies `archive` bytes against the `SHA256SUMS` entry for `archive_name`.
#[cfg(test)]
fn verify_checksum(archive: &[u8], sums: &str, archive_name: &str) -> Result<()> {
    let mut hasher = Sha256::new();
    hasher.update(archive);
    let actual: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    verify_checksum_digest(&actual, sums, archive_name)
}

/// Extracts the `valkyriessh` binary from a gzip-compressed tar stream while
/// enforcing an explicit uncompressed-size ceiling `max_bytes` (#366).
fn extract_binary_from_reader<R: Read>(reader: R, max_bytes: u64) -> Result<Vec<u8>> {
    let mut tar = Archive::new(GzDecoder::new(reader));
    for entry in tar.entries().context("invalid tar archive")? {
        let entry = entry.context("invalid tar entry")?;
        let is_binary = entry
            .path()
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_os_string()))
            .is_some_and(|n| n == "valkyriessh");
        if is_binary {
            if entry.size() > max_bytes {
                anyhow::bail!(
                    "extracted binary size {} bytes exceeds limit of {max_bytes} bytes",
                    entry.size()
                );
            }
            let mut buf = Vec::new();
            let mut limited = entry.take(max_bytes.saturating_add(1));
            limited
                .read_to_end(&mut buf)
                .context("failed to read binary")?;
            if (buf.len() as u64) > max_bytes {
                anyhow::bail!("extracted binary exceeded limit of {max_bytes} bytes");
            }
            return Ok(buf);
        }
    }
    anyhow::bail!("archive does not contain the valkyriessh binary")
}

/// Extracts the `valkyriessh` binary from an in-memory gzip-compressed tar archive.
#[cfg(test)]
fn extract_binary(archive: &[u8]) -> Result<Vec<u8>> {
    extract_binary_from_reader(archive, MAX_BINARY_BYTES)
}

/// Writes `binary` to a temp file next to the current executable and
/// atomically swaps it in.
fn install_binary(binary: &[u8]) -> Result<()> {
    let exe = std::env::current_exe().context("cannot locate current executable")?;
    let dir = exe.parent().context("executable has no parent directory")?;
    let tmp = dir.join(format!(".valkyriessh-update-{}", std::process::id()));

    write_new_file(&tmp, binary)
        .with_context(|| format!("failed to create update staging file {}", tmp.display()))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Err(error) = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755)) {
            let _ = std::fs::remove_file(&tmp);
            return Err(error).context("failed to mark binary executable");
        }
    }

    let result = self_replace::self_replace(&tmp).context("self-replace failed");
    let _ = std::fs::remove_file(&tmp);
    result
}

/// Create a new staging file without following or truncating an existing path.
/// `create_new` is atomic with respect to other creators and fails for both
/// existing files and symlinks.
fn write_new_file(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .with_context(|| format!("could not exclusively create {}", path.display()))?;
    if let Err(error) = file.write_all(bytes) {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(error).with_context(|| format!("failed to write {}", path.display()));
    }
    Ok(())
}

/// Checks whether the running executable's directory is writable by creating
/// and removing an exclusive probe file. `self_replace` writes the replacement
/// there before swapping it in, so a writable directory is required. An
/// existing file or symlink is treated as a collision, never opened or removed.
fn binary_is_replaceable() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let Some(dir) = exe.parent() else {
        return false;
    };
    let probe = dir.join(format!(".valkyriessh-update-probe-{}", std::process::id()));
    can_create_probe(&probe)
}

/// Create and remove a probe without following or deleting an existing path.
/// Returns false on collisions, including pre-existing symlinks.
fn can_create_probe(path: &Path) -> bool {
    let Ok(file) = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    else {
        return false;
    };
    drop(file);
    std::fs::remove_file(path).is_ok()
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn detects_install_method_from_path() {
        let cases = [
            ("/home/u/.cargo/bin/valkyriessh", InstallMethod::Cargo),
            (
                "/opt/homebrew/Cellar/valkyriessh/2.4.1/bin/valkyriessh",
                InstallMethod::Homebrew,
            ),
            (
                "/usr/local/homebrew/bin/valkyriessh",
                InstallMethod::Homebrew,
            ),
            (
                "/nix/store/abc-valkyriessh-2.4.1/bin/valkyriessh",
                InstallMethod::Nix,
            ),
            (
                "/nix/store/abc-valkyriessh-gui-2.6.2/bin/valkyriessh",
                InstallMethod::NixGui,
            ),
            ("/usr/local/bin/valkyriessh", InstallMethod::Manual),
            ("/home/u/bin/valkyriessh", InstallMethod::Manual),
        ];
        for (path, expected) in cases {
            assert_eq!(
                InstallMethod::from_path(&PathBuf::from(path)),
                expected,
                "{path}"
            );
        }
    }

    #[test]
    fn upgrade_command_only_for_package_managers() {
        assert!(InstallMethod::Manual.upgrade_command().is_none());
        // No published Homebrew formula/cask exists for either name (#103):
        // no command must be offered, the UI falls back to the release page.
        assert!(InstallMethod::Homebrew.upgrade_command().is_none());
        assert!(InstallMethod::Cargo.upgrade_command().is_some());
        assert!(InstallMethod::Nix.upgrade_command().is_some());
        assert!(InstallMethod::NixGui.upgrade_command().is_some());
    }

    #[test]
    fn upgrade_commands_are_exact_supported_names() {
        // Lock the strings so stale `omnyssh` names can never creep back in.
        assert_eq!(
            InstallMethod::Cargo.upgrade_command(),
            Some("cargo install valkyriessh --force")
        );
        assert_eq!(
            InstallMethod::Nix.upgrade_command(),
            Some("nix profile upgrade valkyriessh")
        );
        assert_eq!(
            InstallMethod::NixGui.upgrade_command(),
            Some("nix profile upgrade valkyruessh-gui")
        );
    }

    #[test]
    fn is_newer_compares_semver() {
        assert!(is_newer("1.0.2", "1.0.1"));
        assert!(is_newer("1.1.0", "1.0.9"));
        assert!(is_newer("2.0.0", "1.9.9"));
        assert!(!is_newer("1.0.1", "1.0.1"));
        assert!(!is_newer("1.0.0", "1.0.1"));
        // Unparseable versions never trigger an update prompt.
        assert!(!is_newer("not-a-version", "1.0.1"));
        assert!(!is_newer("1.0.2", "garbage"));
    }

    /// Builds a gzip-compressed tar archive containing the given files.
    fn make_targz(files: &[(&str, &[u8])]) -> Vec<u8> {
        use flate2::write::GzEncoder;
        use flate2::Compression;

        let mut builder = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
        for (name, data) in files {
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            builder.append_data(&mut header, name, *data).unwrap();
        }
        builder.into_inner().unwrap().finish().unwrap()
    }

    #[test]
    fn extracts_omny_binary_from_archive() {
        let archive = make_targz(&[("valkyriessh", b"fake-binary-bytes")]);
        let binary = extract_binary(&archive).expect("extract");
        assert_eq!(binary, b"fake-binary-bytes");
    }

    #[test]
    fn extract_fails_when_binary_absent() {
        let archive = make_targz(&[("readme.txt", b"hello")]);
        assert!(extract_binary(&archive).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn updater_temp_file_creation_does_not_follow_existing_symlinks() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().expect("tempdir");
        let sentinel = dir.path().join("sentinel");
        let probe = dir.path().join("probe");
        let staging = dir.path().join("staging");
        std::fs::write(&sentinel, b"keep me").expect("write sentinel");
        symlink(&sentinel, &probe).expect("create probe symlink");
        symlink(&sentinel, &staging).expect("create staging symlink");

        // The probe must refuse the collision and leave both the link and its
        // target untouched. The staging writer must behave the same way.
        assert!(!can_create_probe(&probe));
        assert!(write_new_file(&staging, b"replacement").is_err());
        assert_eq!(std::fs::read(&sentinel).expect("read sentinel"), b"keep me");
        assert!(std::fs::symlink_metadata(&probe)
            .expect("probe link remains")
            .file_type()
            .is_symlink());
        assert!(std::fs::symlink_metadata(&staging)
            .expect("staging link remains")
            .file_type()
            .is_symlink());
    }

    #[test]
    fn write_new_file_writes_fresh_path_and_refuses_existing_path() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("update-stage");
        write_new_file(&path, b"binary").expect("write fresh staging file");
        assert_eq!(std::fs::read(&path).expect("read staging file"), b"binary");
        assert!(write_new_file(&path, b"overwrite").is_err());
        assert_eq!(
            std::fs::read(&path).expect("read unchanged staging file"),
            b"binary"
        );
    }

    #[test]
    fn checksum_manifest_matches_release_platform() {
        assert_eq!(
            checksum_manifest_for_target("aarch64-apple-darwin"),
            "SHA256SUMS-macos"
        );
        assert_eq!(
            checksum_manifest_for_target("x86_64-apple-darwin"),
            "SHA256SUMS-macos"
        );
        assert_eq!(
            checksum_manifest_for_target("x86_64-unknown-linux-gnu"),
            "SHA256SUMS"
        );
        assert_eq!(
            checksum_manifest_for_target("x86_64-pc-windows-msvc"),
            "SHA256SUMS"
        );
    }

    #[test]
    fn checksum_verification() {
        let archive = b"release archive contents";
        let mut hasher = Sha256::new();
        hasher.update(archive);
        let digest: String = hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();

        let sums = format!(
            "{digest}  valkyriessh-x86_64-apple-darwin.tar.gz\nffff  valkyriessh-other.tar.gz\n"
        );
        assert!(verify_checksum(archive, &sums, "valkyriessh-x86_64-apple-darwin.tar.gz").is_ok());

        // Wrong contents fail.
        assert!(
            verify_checksum(b"tampered", &sums, "valkyriessh-x86_64-apple-darwin.tar.gz").is_err()
        );
        // Missing entry fails.
        assert!(verify_checksum(archive, &sums, "valkyriessh-missing.tar.gz").is_err());
    }

    async fn spawn_one_shot_http(raw_response: Vec<u8>) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind loopback");
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut req_buf = [0u8; 1024];
                let _ = sock.read(&mut req_buf).await;
                let _ = sock.write_all(&raw_response).await;
                let _ = sock.shutdown().await;
            }
        });
        format!("http://127.0.0.1:{port}/asset")
    }

    #[tokio::test]
    async fn download_to_temp_file_rejects_oversized_with_and_without_content_length() {
        let dir = tempfile::tempdir().expect("tempdir");
        let client = http_client_with_timeout(Duration::from_secs(5)).expect("client");

        // 1. Declared Content-Length exceeds limit
        let body = vec![b'A'; 64];
        let resp = [
            format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .into_bytes(),
            body,
        ]
        .concat();
        let url = spawn_one_shot_http(resp).await;
        let err = download_to_temp_file(&client, &url, dir.path(), 32)
            .await
            .err()
            .expect("must reject oversized Content-Length");
        assert!(err.to_string().contains("exceeds limit"), "{err}");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);

        // 2. Chunked transfer encoding (no Content-Length) exceeds limit
        let chunk_payload = "B".repeat(40);
        let chunked = format!(
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{:x}\r\n{}\r\n0\r\n\r\n",
            chunk_payload.len(),
            chunk_payload
        );
        let url = spawn_one_shot_http(chunked.into_bytes()).await;
        let err = download_to_temp_file(&client, &url, dir.path(), 32)
            .await
            .err()
            .expect("must reject oversized chunked stream");
        assert!(err.to_string().contains("exceeded maximum size"), "{err}");
        assert_eq!(
            std::fs::read_dir(dir.path()).unwrap().count(),
            0,
            "temp file must be cleaned up on oversized failure"
        );
    }

    #[tokio::test]
    async fn download_text_bounded_rejects_oversized_manifest() {
        let client = http_client_with_timeout(Duration::from_secs(5)).expect("client");
        let payload = "x".repeat(128);
        let chunked = format!(
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{:x}\r\n{}\r\n0\r\n\r\n",
            payload.len(),
            payload
        );
        let url = spawn_one_shot_http(chunked.into_bytes()).await;
        let err = download_text_bounded(&client, &url, 64)
            .await
            .expect_err("oversized manifest must fail");
        assert!(err.to_string().contains("exceeded maximum size"), "{err}");
    }

    #[test]
    fn extract_binary_from_reader_rejects_oversized_uncompressed_entry() {
        let big = vec![0x55u8; 2048];
        let archive = make_targz(&[("valkyriessh", &big)]);
        let err = extract_binary_from_reader(&archive[..], 1024)
            .expect_err("oversized binary must be rejected");
        assert!(err.to_string().contains("exceeds limit"), "{err}");
    }

    #[tokio::test]
    async fn normal_archive_streams_verifies_extracts_and_cleans_up_temp_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let client = http_client_with_timeout(Duration::from_secs(5)).expect("client");
        let archive = make_targz(&[("valkyriessh", b"valid-binary-payload")]);

        let resp = [
            format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                archive.len()
            )
            .into_bytes(),
            archive.clone(),
        ]
        .concat();
        let url = spawn_one_shot_http(resp).await;
        let (guard, digest) = download_to_temp_file(&client, &url, dir.path(), MAX_ARCHIVE_BYTES)
            .await
            .expect("stream archive");

        let sums = format!("{digest}  valkyriessh-test.tar.gz\n");
        verify_checksum_digest(&digest, &sums, "valkyriessh-test.tar.gz")
            .expect("checksum matches");

        let file = std::fs::File::open(guard.path()).expect("reopen temp archive");
        let extracted = extract_binary_from_reader(file, MAX_BINARY_BYTES).expect("extract");
        assert_eq!(extracted, b"valid-binary-payload");

        let temp_path = guard.path().to_path_buf();
        drop(guard);
        assert!(!temp_path.exists(), "temp file must be removed on drop");
    }

    #[test]
    fn release_metadata_policy_rejects_downgrade_replay_prerelease_stale_and_skew() {
        let now = DateTime::parse_from_rfc3339("2026-12-30T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let strict_policy = UpdatePolicy {
            max_age_days: Some(30),
            max_future_skew_secs: MAX_FUTURE_SKEW_SECS,
        };

        // Valid strict upgrade within freshness window.
        let valid = GithubRelease {
            tag_name: "v2.10.0".to_string(),
            draft: false,
            prerelease: false,
            published_at: Some("2026-12-29T12:00:00Z".to_string()),
        };
        assert_eq!(
            validate_release_metadata("2.9.10", None, &valid, now, strict_policy).unwrap(),
            Version::parse("2.10.0").unwrap()
        );

        // Downgrade rejected.
        let downgrade = GithubRelease {
            tag_name: "v2.9.0".to_string(),
            ..valid.clone()
        };
        assert!(matches!(
            validate_release_metadata("2.9.10", None, &downgrade, now, strict_policy),
            Err(UpdateRejection::DowngradeOrReplay { .. })
        ));

        // Same-version replay rejected.
        let replay = GithubRelease {
            tag_name: "v2.9.10".to_string(),
            ..valid.clone()
        };
        assert!(matches!(
            validate_release_metadata("2.9.10", None, &replay, now, strict_policy),
            Err(UpdateRejection::DowngradeOrReplay { .. })
        ));

        // Replay below high-water mark rejected even if > current.
        assert!(matches!(
            validate_release_metadata("2.9.10", Some("2.10.0"), &valid, now, strict_policy),
            Err(UpdateRejection::DowngradeOrReplay { .. })
        ));

        // Prerelease and draft rejected on stable channel.
        let prerelease = GithubRelease {
            prerelease: true,
            ..valid.clone()
        };
        assert!(matches!(
            validate_release_metadata("2.9.10", None, &prerelease, now, strict_policy),
            Err(UpdateRejection::NotStableRelease { .. })
        ));

        // Stale metadata rejected when max_age_days is set.
        let stale = GithubRelease {
            published_at: Some("2026-01-01T00:00:00Z".to_string()),
            ..valid.clone()
        };
        assert!(matches!(
            validate_release_metadata("2.9.10", None, &stale, now, strict_policy),
            Err(UpdateRejection::StaleMetadata { max_age_days: 30 })
        ));

        // Future timestamp beyond 24h clock-skew tolerance rejected.
        let future = GithubRelease {
            published_at: Some("2027-01-05T00:00:00Z".to_string()),
            ..valid.clone()
        };
        assert!(matches!(
            validate_release_metadata("2.9.10", None, &future, now, strict_policy),
            Err(UpdateRejection::FutureTimestamp)
        ));

        // Slight clock skew (+2h) tolerated.
        let slight_skew = GithubRelease {
            published_at: Some("2026-12-30T14:00:00Z".to_string()),
            ..valid.clone()
        };
        assert!(
            validate_release_metadata("2.9.10", None, &slight_skew, now, strict_policy).is_ok()
        );

        // Malformed timestamp rejected.
        let bad_ts = GithubRelease {
            published_at: Some("not-a-timestamp".to_string()),
            ..valid
        };
        assert!(matches!(
            validate_release_metadata("2.9.10", None, &bad_ts, now, strict_policy),
            Err(UpdateRejection::MalformedTimestamp { .. })
        ));
    }

    #[tokio::test]
    async fn perform_update_refuses_downgrade_before_network() {
        let info = UpdateInfo {
            current: "2.9.10".to_string(),
            latest: "2.9.0".to_string(),
            tag: "v2.9.0".to_string(),
            method: InstallMethod::Manual,
            can_self_update: true,
        };
        let err = perform_update(&info)
            .await
            .expect_err("downgrade must be refused before any network request");
        assert!(err.to_string().contains("refusing non-upgrade"), "{err}");
    }
}
