use anyhow::{Context, Result};
use std::path::PathBuf;

/// Expand `~` to an absolute path using $HOME.
pub fn expand(path: &str) -> Result<PathBuf> {
    let expanded = shellexpand::tilde(path);
    Ok(PathBuf::from(expanded.as_ref()))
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
