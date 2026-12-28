use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::path::{Path, PathBuf};

use crate::output::Reason;
use crate::paths;

/// tmignore state — the list of exclusions we applied via tmutil. Stored in
/// ~/.config/tmignore/state.json. Used by `list` and `reset`.
#[derive(Debug, Serialize, Deserialize)]
pub struct State {
    #[serde(default = "default_version")]
    pub version: u32,

    #[serde(default)]
    pub exclusions: BTreeMap<PathBuf, ExclusionRecord>,

    /// Summary of the last completed (non-dry-run) scan. Shown by `status`
    /// and the menu bar app, which also schedules the next run from it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_scan: Option<LastScan>,
}

impl Default for State {
    fn default() -> Self {
        State {
            version: default_version(),
            exclusions: BTreeMap::new(),
            last_scan: None,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct LastScan {
    pub finished_at: DateTime<Utc>,
    pub duration_secs: f64,
    pub visited_dirs: u64,
    pub excluded_new: usize,
    pub bytes_new: u64,
    pub already_excluded: usize,
    pub bytes_already: u64,
    pub failures: usize,
}

fn default_version() -> u32 {
    1
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ExclusionRecord {
    pub added_at: DateTime<Utc>,
    pub reason: String,
}

/// Held around every load–change–save of state.json, so a folder added while a
/// scan runs isn't lost when the scan writes its results. Waits for its turn.
pub fn lock() -> Result<std::fs::File> {
    let file = paths::open_lock_file("state.lock")?;
    file.lock().context("failed to lock state.lock")?;
    Ok(file)
}

/// Changes state.json in one step.
pub fn update(change: impl FnOnce(&mut State)) -> Result<()> {
    let _lock = lock()?;
    let mut state = State::load()?;
    change(&mut state);
    state.save()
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
        let mut state: State = serde_json::from_str(&text)
            .with_context(|| format!("failed to parse state: {}", path.display()))?;
        // Version 0 only ever came from a State::default() bug — normalize.
        if state.version == 0 {
            state.version = default_version();
        }
        Ok(state)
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

    /// Record an exclusion. For an already-tracked path only the reason is
    /// refreshed — `added_at` keeps the original timestamp.
    pub fn add(&mut self, path: &Path, reason: String) {
        match self.exclusions.entry(path.to_path_buf()) {
            Entry::Occupied(mut e) => e.get_mut().reason = reason,
            Entry::Vacant(e) => {
                e.insert(ExclusionRecord {
                    added_at: Utc::now(),
                    reason,
                });
            }
        }
    }

    pub fn remove(&mut self, path: &Path) -> Option<ExclusionRecord> {
        self.exclusions.remove(path)
    }

    /// Drops the records of folders that were deleted; the exclusion went with
    /// them. Folders added by hand stay, so they can still be taken off the
    /// list, and so do those on a disk that isn't connected.
    pub fn forget_deleted(&mut self) {
        let manual = Reason::Manual.short();
        self.exclusions.retain(|path, record| {
            record.reason == manual
                || !matches!(path.try_exists(), Ok(false))
                || on_missing_volume(path)
        });
    }
}

fn on_missing_volume(path: &Path) -> bool {
    path.strip_prefix("/Volumes")
        .ok()
        .and_then(|rest| rest.components().next())
        .is_some_and(|volume| !Path::new("/Volumes").join(volume).exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_deleted_folders_are_forgotten() {
        let mut state = State::default();
        let here = std::env::temp_dir();
        let gone = here.join("tmignore-no-such-folder");
        let gone_by_hand = here.join("tmignore-no-such-manual-folder");
        let unplugged = PathBuf::from("/Volumes/tmignore no such disk/node_modules");
        for path in [&here, &gone, &unplugged] {
            state.add(path, Reason::Cache.short());
        }
        state.add(&gone_by_hand, Reason::Manual.short());

        state.forget_deleted();
        let left: Vec<_> = state.exclusions.keys().collect();
        assert_eq!(left.len(), 3);
        assert!(!left.contains(&&gone));
    }
}
