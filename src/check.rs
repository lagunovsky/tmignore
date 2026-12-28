//! `tmignore check`: the rules of a scan applied to a few folders, for the
//! app, which learns from macOS which folders have changed. New dependency
//! folders and caches get excluded within a minute, without walking the home
//! folder.

use anyhow::Result;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::config::Config;
use crate::ignore_layers::{IgnoreHierarchy, TMIGNORE};
use crate::output::{self, Reason};
use crate::scanner::{Rules, Verdict, cache_folders};
use crate::{sentinels, state, tmutil};

#[derive(Debug, Default)]
pub struct CheckReport {
    pub excluded: Vec<(PathBuf, Reason)>,
    pub failures: Vec<(PathBuf, String)>,
}

/// Excludes what a scan would exclude among `folders`, the folders directly in
/// them, the folders that hold them, and the caches known by path. The caller
/// holds the scan lock.
pub fn run(config: &Config, folders: &[PathBuf]) -> Result<CheckReport> {
    let mut report = CheckReport::default();
    for (path, reason) in find(config, folders) {
        match tmutil::add_exclusion(&path) {
            Ok(()) => {
                output::exclusion_line(&path, &reason, None, output::Action::Excluded);
                report.excluded.push((path, reason));
            }
            Err(e) => report.failures.push((path, format!("{e:#}"))),
        }
    }
    if !report.excluded.is_empty() {
        state::update(|state| {
            for (path, reason) in &report.excluded {
                state.add(path, reason.short());
            }
        })?;
    }
    Ok(report)
}

/// The folders to exclude that aren't yet, alone or with a parent.
fn find(config: &Config, folders: &[PathBuf]) -> Vec<(PathBuf, Reason)> {
    let caches = cache_folders(config);
    let mut checker = Checker::new(config, &caches);

    for folder in folders {
        // macOS reports real paths, while a scan root may be a symlink
        let folder = checker.under_root(folder);
        if checker.descends_into(&folder) {
            for child in subfolders(&folder) {
                checker.descends_into(&child);
            }
        }
    }
    for (cache, reason) in caches {
        if cache.exists() {
            // Reads the ignore files above it, which may keep it in backups
            if let Some(parent) = cache.parent() {
                checker.descends_into(parent);
            }
            if !checker.rules.hierarchy.matched(&cache, true).is_whitelist() {
                checker.found.push((cache, reason));
            }
        }
    }

    let mut found = checker.found;
    found.sort_by(|a, b| a.0.cmp(&b.0));
    // Parents come first, so a folder inside one already kept is dropped
    let mut kept: HashSet<PathBuf> = HashSet::new();
    found.retain(|(path, _)| {
        let covered = path
            .ancestors()
            .any(|p| kept.contains(p) || matches!(tmutil::is_excluded(p), Ok(true)));
        !covered && kept.insert(path.clone())
    });
    found
}

/// Follows the scan's path from a root down to single folders, remembering
/// where the walk would have stopped.
struct Checker {
    /// Scan roots as configured, with their real paths.
    roots: Vec<(PathBuf, PathBuf)>,
    ignore_names: Vec<String>,
    rules: Rules,
    visited: HashMap<PathBuf, bool>,
    found: Vec<(PathBuf, Reason)>,
}

impl Checker {
    fn new(config: &Config, caches: &[(PathBuf, Reason)]) -> Self {
        let mut ignore_names = config.local_ignore_files.clone();
        if !ignore_names.iter().any(|name| name == TMIGNORE) {
            ignore_names.push(TMIGNORE.to_string());
        }
        let cache_paths = caches.iter().map(|(path, _)| path.clone());
        Self {
            roots: config
                .scan_paths
                .iter()
                .map(|root| {
                    let real = root.canonicalize().unwrap_or_else(|_| root.clone());
                    (root.clone(), real)
                })
                .collect(),
            ignore_names,
            rules: Rules {
                exclude_set: config
                    .exclude_paths
                    .iter()
                    .cloned()
                    .chain(cache_paths)
                    .collect(),
                sentinel_map: sentinels::build_sentinel_map(&config.extra_sentinels),
                hierarchy: IgnoreHierarchy::with_global(&config.global_ignore_files),
            },
            visited: HashMap::new(),
            found: Vec::new(),
        }
    }

    fn under_root(&self, folder: &Path) -> PathBuf {
        self.roots
            .iter()
            .find_map(|(root, real)| Some(root.join(folder.strip_prefix(real).ok()?)))
            .unwrap_or_else(|| folder.to_path_buf())
    }

    /// Whether a scan would look inside `dir`. Notes `dir`, or the folder
    /// above it where the scan stops, if that one is to be excluded.
    fn descends_into(&mut self, dir: &Path) -> bool {
        if let Some(&known) = self.visited.get(dir) {
            return known;
        }
        let reached = self.roots.iter().any(|(root, _)| root == dir)
            || dir.parent().is_some_and(|p| self.descends_into(p));
        let descends = reached && self.visit(dir);
        self.visited.insert(dir.to_path_buf(), descends);
        descends
    }

    fn visit(&mut self, dir: &Path) -> bool {
        // The folder may be gone by now; symlinks aren't followed, except a root
        let is_root = self.roots.iter().any(|(root, _)| root == dir);
        if !is_root && !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            return false;
        }
        for name in &self.ignore_names {
            let file = dir.join(name);
            if file.is_file() {
                self.rules.hierarchy.add_local(&file);
            }
        }
        match self.rules.classify(dir) {
            Verdict::Descend => true,
            Verdict::Skip => false,
            Verdict::Exclude(reason) => {
                self.found.push((dir.to_path_buf(), reason));
                false
            }
        }
    }
}

fn subfolders(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
        .map(|entry| entry.path())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::RawConfig;

    /// A scan root with the given folders and files, and a config for it.
    fn project(name: &str, folders: &[&str], files: &[(&str, &str)]) -> (PathBuf, Config) {
        let root =
            std::env::temp_dir().join(format!("tmignore-check-{name}-{}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).unwrap();
        }
        for folder in folders {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        for (file, text) in files {
            std::fs::write(root.join(file), text).unwrap();
        }
        let mut config = Config::from_raw(RawConfig::default()).unwrap();
        config.scan_paths = vec![root.clone()];
        config.exclude_paths = vec![root.join("skipped")];
        config.cache_paths = vec![root.join("cache"), root.join("kept-cache")];
        (root, config)
    }

    fn found(config: &Config, root: &Path, changed: &[&str]) -> Vec<String> {
        // As macOS reports them: real paths
        let real = root.canonicalize().unwrap();
        let changed: Vec<PathBuf> = changed.iter().map(|p| real.join(p)).collect();
        find(config, &changed)
            .into_iter()
            .map(|(path, _)| path.strip_prefix(root).unwrap().display().to_string())
            .collect()
    }

    #[test]
    fn finds_folders_in_above_and_at_the_changed_one() {
        let (root, config) = project(
            "find",
            &["app/node_modules/x/node_modules", "app/src", "other/target"],
            &[
                ("app/package.json", ""),
                ("app/node_modules/x/package.json", ""),
                ("other/Cargo.toml", ""),
            ],
        );
        let expected = vec!["app/node_modules"];
        assert_eq!(found(&config, &root, &["app"]), expected);
        assert_eq!(found(&config, &root, &["app/node_modules"]), expected);
        assert_eq!(found(&config, &root, &["app/node_modules/x"]), expected);
        assert_eq!(found(&config, &root, &["app/src"]), Vec::<String>::new());
        assert_eq!(found(&config, &root, &["app/gone"]), Vec::<String>::new());

        // Once excluded, it is not found again, nor is anything inside
        tmutil::add_exclusion(&root.join("app/node_modules")).unwrap();
        let changed = ["app", "app/node_modules/x"];
        assert_eq!(found(&config, &root, &changed), Vec::<String>::new());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn follows_ignore_files_and_skipped_folders() {
        let (root, config) = project(
            "rules",
            &[
                "a/b/generated",
                "a/keep/node_modules",
                "skipped/node_modules",
                "cache",
                "kept-cache",
            ],
            &[
                (
                    ".tmignore",
                    "generated/\n!/a/keep/node_modules/\n!/kept-cache/\n",
                ),
                ("a/keep/package.json", ""),
                ("skipped/package.json", ""),
            ],
        );
        let changed = ["a/b", "a/keep", "skipped"];
        assert_eq!(found(&config, &root, &changed), ["a/b/generated", "cache"]);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
