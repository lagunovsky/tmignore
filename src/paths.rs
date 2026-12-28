use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

use crate::output;

/// Expand `~` to an absolute path, given the home folder.
pub fn expand(path: &str, home: &Path) -> PathBuf {
    if path == "~" {
        home.to_path_buf()
    } else if let Some(rest) = path.strip_prefix("~/") {
        home.join(rest)
    } else {
        PathBuf::from(path)
    }
}

/// Paths as the app sends them: separated by NUL, the one byte a path can't
/// have.
pub fn read_nul_separated(mut input: impl std::io::Read) -> Result<Vec<PathBuf>> {
    use std::os::unix::ffi::OsStrExt;
    let mut bytes = Vec::new();
    input
        .read_to_end(&mut bytes)
        .context("failed to read folders from standard input")?;
    Ok(bytes
        .split(|b| *b == 0)
        .filter(|part| !part.is_empty())
        .map(|part| PathBuf::from(std::ffi::OsStr::from_bytes(part)))
        .collect())
}

/// The reverse of `expand`, for writing a folder to the config: `~` for the
/// home folder, wildcard characters in names escaped so they stay literal.
pub fn to_config(path: &Path) -> Result<String> {
    let text = |p: &Path| {
        p.to_str()
            .map(globset::escape)
            .with_context(|| format!("{} is not valid UTF-8", p.display()))
    };
    match path.strip_prefix(home()?) {
        Ok(rest) => Ok(format!("~/{}", text(rest)?)),
        Err(_) => text(path),
    }
}

/// Config base directory: `$XDG_CONFIG_HOME/tmignore` or `~/.config/tmignore`.
/// Earlier builds used `dirs::config_dir()`, which on macOS resolves to
/// `~/Library/Application Support` — migrate that directory if present.
#[expect(
    clippy::disallowed_methods,
    reason = "looks for what earlier builds left there"
)]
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
            // If the move fails, start fresh in the new location
            let moved =
                std::fs::create_dir_all(&base).and_then(|()| std::fs::rename(&legacy, &dir));
            if let Err(e) = moved {
                output::warn(format!("could not move {}: {e}", legacy.display()));
            }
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

/// Opens a lock file next to the config, creating it if needed.
pub fn open_lock_file(name: &str) -> Result<std::fs::File> {
    let dir = config_dir()?;
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(name);
    std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .with_context(|| format!("failed to open {}", path.display()))
}

#[expect(clippy::disallowed_methods, reason = "the one caller")]
pub fn home() -> Result<PathBuf> {
    dirs::home_dir().context("cannot determine home directory")
}

/// Expands `*`, `?`, `[…]` and `{a,b}` in path components against the file
/// system, so a cache path can name folders that change with versions
/// (`~/Library/Application Support/JetBrains/*/plugins`). A path without
/// wildcards comes back as is, whether or not it exists.
pub fn expand_glob(path: &Path) -> Vec<PathBuf> {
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
