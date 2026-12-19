use anyhow::Context;
use serde::{Deserialize, Serialize};

use crate::utils::platform;

/// Scope of a command snippet.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SnippetScope {
    /// Available for any host.
    Global,
    /// Available only for a specific host (identified by name).
    Host,
}

/// Risk classification of a saved snippet (#222 — F3 of #189).
///
/// Drives the confirmation strength for fleet operations: [`Self::Destructive`]
/// and [`Self::Privileged`] snippets need a stronger separate confirmation and
/// can never auto-run or be scheduled. Entries written before this field
/// existed parse as [`SnippetRisk::Low`] (serde default), so legacy files keep
/// working untouched — routine commands stay the safe default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SnippetRisk {
    /// Legacy or not-yet-reviewed command; requires stronger confirmation.
    #[default]
    Unclassified,
    /// Routine, explicitly classified non-destructive command.
    Low,
    /// State-changing but recoverable (e.g. restarting a service).
    Normal,
    /// Destroys or overwrites data — separate stronger confirmation required.
    Destructive,
    /// Runs with elevated privileges — separate stronger confirmation required.
    Privileged,
}

impl SnippetRisk {
    /// True when fleet operations must demand the stronger separate
    /// confirmation (#222): destructive or privileged commands only.
    pub fn is_risky(self) -> bool {
        matches!(self, Self::Unclassified | Self::Destructive | Self::Privileged)
    }
}

/// A saved command snippet stored in `~/.config/valkyriessh/snippets.toml`.
/// Mirrors the format defined in §7 of the technical specification.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snippet {
    pub name: String,
    pub command: String,
    pub scope: SnippetScope,
    /// Required when `scope == Host`.
    pub host: Option<String>,
    pub tags: Option<Vec<String>>,
    /// Named placeholder parameters, e.g. `["service_name"]`.
    pub params: Option<Vec<String>>,
    /// Risk classification driving fleet-operation confirmation strength
    /// (#222). `None` — legacy files and entries saved before the field
    /// existed — behaves like [`SnippetRisk::Low`]; the field is omitted from
    /// the file again in that case so old snippets round-trip byte-for-byte.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk: Option<SnippetRisk>,
}

impl Snippet {
    /// Effective risk classification; entries without the field behave like
    /// [`SnippetRisk::Unclassified`].
    pub fn risk_level(&self) -> SnippetRisk {
        self.risk.unwrap_or(SnippetRisk::Unclassified)
    }

    /// True when fleet operations must demand the stronger separate
    /// confirmation for this snippet (#222).
    pub fn is_risky(&self) -> bool {
        self.risk_level().is_risky()
    }
}

/// Root container that maps to the TOML array-of-tables format.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct SnippetsFile {
    #[serde(default)]
    pub snippets: Vec<Snippet>,
}

/// Loads snippets from `~/.config/valkyriessh/snippets.toml`.
///
/// Returns an empty `Vec` if the file does not exist yet.
///
/// # Errors
/// Returns an error if the file exists but cannot be read or parsed.
pub fn load_snippets() -> anyhow::Result<Vec<Snippet>> {
    let path = platform::snippets_config_path().context("Cannot determine snippets config path")?;

    if !path.exists() {
        return Ok(Vec::new());
    }

    let content = std::fs::read_to_string(&path)
        .with_context(|| format!("Failed to read {}", path.display()))?;

    let file: SnippetsFile =
        toml::from_str(&content).with_context(|| format!("Failed to parse {}", path.display()))?;

    Ok(file.snippets)
}

/// Persists snippets to `~/.config/valkyriessh/snippets.toml`.
///
/// # Errors
/// Returns an error if the directory cannot be created or the file cannot
/// be written.
pub fn save_snippets(snippets: &[Snippet]) -> anyhow::Result<()> {
    let dir = platform::app_config_dir().context("Cannot determine app config directory")?;

    std::fs::create_dir_all(&dir)
        .with_context(|| format!("Failed to create directory {}", dir.display()))?;

    let path = dir.join("snippets.toml");

    let file = SnippetsFile {
        snippets: snippets.to_vec(),
    };
    let content = toml::to_string_pretty(&file).context("Failed to serialise snippets")?;
    super::write_private_file(&path, content.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Legacy entries remain readable but are not silently trusted as low risk.
    #[test]
    fn legacy_entries_require_stronger_confirmation_until_classified() {
        let file: SnippetsFile = toml::from_str(
            "[[snippets]]\nname = \"disk\"\ncommand = \"df -h\"\nscope = \"global\"\n",
        )
        .expect("a legacy entry must still parse");
        let s = &file.snippets[0];
        assert_eq!(s.risk, None);
        assert_eq!(s.risk_level(), SnippetRisk::Unclassified);
        assert!(s.is_risky());
    }

    #[test]
    fn risk_round_trips_through_toml() {
        let s = Snippet {
            name: "wipe".into(),
            command: "rm -rf /data/{{target}}".into(),
            scope: SnippetScope::Global,
            host: None,
            tags: None,
            params: Some(vec!["target".into()]),
            risk: Some(SnippetRisk::Destructive),
        };
        let file = SnippetsFile { snippets: vec![s] };
        let written = toml::to_string(&file).expect("serialize");
        assert!(written.contains("destructive"), "{written}");
        let back: SnippetsFile = toml::from_str(&written).expect("deserialize");
        assert_eq!(back.snippets[0].risk, Some(SnippetRisk::Destructive));
        assert!(back.snippets[0].is_risky());
    }

    /// Saving legacy entries must not add the field to their files.
    #[test]
    fn saving_legacy_entries_omits_the_risk_field() {
        let s = Snippet {
            name: "uptime".into(),
            command: "uptime".into(),
            scope: SnippetScope::Global,
            host: None,
            tags: None,
            params: None,
            risk: None,
        };
        let file = SnippetsFile { snippets: vec![s] };
        let written = toml::to_string(&file).expect("serialize");
        assert!(!written.contains("risk"), "{written}");
    }

    #[test]
    fn only_destructive_and_privileged_count_as_risky() {
        assert!(SnippetRisk::Unclassified.is_risky());
        assert!(!SnippetRisk::Low.is_risky());
        assert!(!SnippetRisk::Normal.is_risky());
        assert!(SnippetRisk::Destructive.is_risky());
        assert!(SnippetRisk::Privileged.is_risky());
        assert_eq!(SnippetRisk::default(), SnippetRisk::Unclassified);
    }
}
