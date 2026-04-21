use anyhow::{Context, Result};
use std::path::PathBuf;

/// Expand `~` to an absolute path using $HOME.
pub fn expand(path: &str) -> Result<PathBuf> {
    let expanded = shellexpand::tilde(path);
    Ok(PathBuf::from(expanded.as_ref()))
}

/// Config base directory: `$XDG_CONFIG_HOME/tmignore` or `~/.config/tmignore`.
pub fn config_dir() -> Result<PathBuf> {
    let base = dirs::config_dir().context("cannot determine config directory")?;
    Ok(base.join("tmignore"))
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
