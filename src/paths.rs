use anyhow::{Context, Result};
use std::path::PathBuf;

/// Expand `~` to an absolute path using $HOME.
pub fn expand(path: &str) -> PathBuf {
    let home = || dirs::home_dir().unwrap_or_default();
    if path == "~" {
        home()
    } else if let Some(rest) = path.strip_prefix("~/") {
        home().join(rest)
    } else {
        PathBuf::from(path)
    }
}

/// Config base directory: `$XDG_CONFIG_HOME/tmignore` or `~/.config/tmignore`.
/// Earlier builds used `dirs::config_dir()`, which on macOS resolves to
/// `~/Library/Application Support` — migrate that directory if present.
pub fn config_dir() -> Result<PathBuf> {
    let base = match std::env::var_os("XDG_CONFIG_HOME") {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => home()?.join(".config"),
    };
    let dir = base.join("tmignore");

    if !dir.exists()
        && let Some(legacy_base) = dirs::config_dir()
    {
        let legacy = legacy_base.join("tmignore");
        if legacy != dir && legacy.exists() {
            // Best-effort: if the move fails we just start fresh in the
            // new location.
            if let Some(parent) = dir.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::rename(&legacy, &dir);
        }
    }
    Ok(dir)
}

pub fn config_file() -> Result<PathBuf> {
    Ok(config_dir()?.join("config.toml"))
}

pub fn state_file() -> Result<PathBuf> {
    Ok(config_dir()?.join("state.json"))
}

pub fn home() -> Result<PathBuf> {
    dirs::home_dir().context("cannot determine home directory")
}

/// Expands `*`, `?`, `[…]` and `{a,b}` in path components against the file
/// system, so a cache path can name folders that change with versions
/// (`~/Library/Application Support/JetBrains/*/plugins`). A path without
/// wildcards comes back as is, whether or not it exists.
pub fn expand_glob(path: &std::path::Path) -> Vec<PathBuf> {
    use std::path::Component;
    let is_pattern = |s: &str| s.contains(['*', '?', '[', '{']);
    let mut matches = vec![PathBuf::new()];
    let mut had_pattern = false;
    for component in path.components() {
        let part = component.as_os_str().to_string_lossy();
        if matches!(component, Component::Normal(_)) && is_pattern(&part) {
            had_pattern = true;
            let Ok(glob) = globset::Glob::new(&part) else {
                return Vec::new();
            };
            let component_glob = glob.compile_matcher();
            matches = matches
                .iter()
                .filter_map(|dir| std::fs::read_dir(dir).ok())
                .flatten()
                .flatten()
                .filter(|entry| component_glob.is_match(entry.file_name()))
                .map(|entry| entry.path())
                .collect();
            matches.sort();
        } else {
            for m in &mut matches {
                m.push(component);
            }
        }
    }
    // Components after a wildcard were appended blindly: `*/plugins` must
    // not yield `Toolbox/plugins` when there is no such folder
    if had_pattern {
        matches.retain(|m| m.exists());
    }
    matches
}
