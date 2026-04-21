use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::paths;

/// tmignore state — the list of exclusions we applied via tmutil. Stored in
/// ~/.config/tmignore/state.json. Used by `list` and `reset`.
#[derive(Debug, Serialize, Deserialize, Default)]
pub struct State {
    #[serde(default = "default_version")]
    pub version: u32,

    #[serde(default)]
    pub exclusions: BTreeMap<PathBuf, ExclusionRecord>,
}

fn default_version() -> u32 {
    1
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ExclusionRecord {
    pub added_at: DateTime<Utc>,
    pub reason: String,
}

impl State {
    pub fn load() -> Result<Self> {
        let path = paths::state_file()?;
        if !path.exists() {
            return Ok(State::default());
        }
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("failed to read state: {}", path.display()))?;
        if text.trim().is_empty() {
            return Ok(State::default());
        }
        serde_json::from_str(&text)
            .with_context(|| format!("failed to parse state: {}", path.display()))
    }

    pub fn save(&self) -> Result<()> {
        let path = paths::state_file()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string_pretty(self)?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, text)
            .with_context(|| format!("failed to write state: {}", tmp.display()))?;
        std::fs::rename(&tmp, &path)
            .with_context(|| format!("failed to rename state: {}", path.display()))?;
        Ok(())
    }

    pub fn add(&mut self, path: &Path, reason: String) {
        self.exclusions.insert(
            path.to_path_buf(),
            ExclusionRecord {
                added_at: Utc::now(),
                reason,
            },
        );
    }

    pub fn remove(&mut self, path: &Path) -> Option<ExclusionRecord> {
        self.exclusions.remove(path)
    }
}
