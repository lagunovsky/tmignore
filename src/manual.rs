//! Folders the user adds and removes by hand: `tmignore add` / `remove` and
//! the + and − buttons in the app. They live in `cache_paths` in config.toml,
//! so every scan excludes them again if the exclusion gets lost.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

use crate::{config, output, paths, state, tmutil};

/// Exclude each folder right away. One bad folder doesn't stop the others;
/// the error names all that failed.
pub fn add(folders: &[PathBuf], config_path: &Path) -> Result<()> {
    each(folders, |folder| {
        let path = exclude(folder, config_path)?;
        output::success(format!("excluded {}", path.display()));
        Ok(())
    })
}

/// Put each folder back into backups and stop excluding it on scans. The
/// caller holds the scan lock: a scan that has already read the config would
/// exclude the folder again.
pub fn remove(folders: &[PathBuf], config_path: &Path) -> Result<()> {
    each(folders, |folder| {
        let path = include(folder, config_path)?;
        output::success(format!("back in backups: {}", path.display()));
        Ok(())
    })
}

fn each(folders: &[PathBuf], mut action: impl FnMut(&Path) -> Result<()>) -> Result<()> {
    let errors: Vec<String> = folders
        .iter()
        .filter_map(|folder| action(folder).err())
        .map(|e| format!("{e:#}"))
        .collect();
    if !errors.is_empty() {
        anyhow::bail!(errors.join("; "));
    }
    Ok(())
}

fn exclude(folder: &Path, config_path: &Path) -> Result<PathBuf> {
    let path = folder
        .canonicalize()
        .with_context(|| format!("cannot open {}", folder.display()))?;
    check_excludable(&path, &paths::home()?)?;

    // The attribute goes first: it is what macOS may refuse, and then nothing
    // has been written yet.
    let was_excluded = tmutil::is_excluded(&path)?;
    if !was_excluded {
        tmutil::add_exclusion(&path)?;
    }
    if let Err(e) = config::add_cache_path(config_path, &path) {
        if !was_excluded && let Err(undo) = tmutil::remove_exclusion(&path) {
            return Err(e.context(format!("{} stays excluded: {undo:#}", path.display())));
        }
        return Err(e);
    }
    state::update(|state| state.add(&path, output::Reason::Manual.short()))?;
    Ok(path)
}

fn include(folder: &Path, config_path: &Path) -> Result<PathBuf> {
    // A folder that is gone can still be taken off the list.
    let path = match folder.canonicalize() {
        Ok(path) => path,
        Err(_) => std::path::absolute(folder)
            .with_context(|| format!("invalid path: {}", folder.display()))?,
    };
    config::check_removable(config_path, &path)?;
    if path.exists() && tmutil::is_excluded(&path)? {
        tmutil::remove_exclusion(&path)?;
    }
    config::remove_cache_path(config_path, &path)?;
    state::update(|state| {
        state.remove(&path);
    })?;
    Ok(path)
}

fn check_excludable(path: &Path, home: &Path) -> Result<()> {
    if !path.is_dir() {
        anyhow::bail!("{} is not a folder", path.display());
    }
    let home = home.canonicalize().unwrap_or_else(|_| home.to_path_buf());
    if home.starts_with(path) {
        anyhow::bail!(
            "{} holds your whole home folder, so nothing of yours would be backed up",
            path.display()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_and_its_parents_cannot_be_excluded() {
        let home = std::env::temp_dir().join(format!("tmignore-home-{}", std::process::id()));
        let inside = home.join("models");
        std::fs::create_dir_all(&inside).unwrap();
        let real_home = home.canonicalize().unwrap();

        assert!(check_excludable(&real_home, &home).is_err());
        assert!(check_excludable(Path::new("/"), &home).is_err());
        assert!(check_excludable(&real_home.join("models"), &home).is_ok());

        std::fs::write(home.join("file"), "").unwrap();
        assert!(check_excludable(&real_home.join("file"), &home).is_err());
        std::fs::remove_dir_all(&home).unwrap();
    }
}
