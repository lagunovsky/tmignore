use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::paths;

/// Raw TOML representation of the config. All fields optional — defaults are
/// applied after loading via `Config::from_raw`.
#[derive(Debug, Default, Deserialize, Serialize)]
pub struct RawConfig {
    #[serde(default)]
    pub scan_paths: Vec<String>,

    #[serde(default)]
    pub exclude_paths: Vec<String>,

    /// Pairs in the form `[[known_patterns]] directory = "..." sentinel = "..."`.
    /// Added to the built-in sentinel list.
    #[serde(default)]
    pub known_patterns: Vec<KnownPattern>,

    /// System cache paths (no sentinel check). Added to the built-in list.
    #[serde(default)]
    pub cache_paths: Vec<String>,

    /// Cache paths to disable (from the built-in list) — removed before merging.
    #[serde(default)]
    pub disabled_cache_paths: Vec<String>,

    /// File names picked up as local ignore files (gitignore syntax).
    /// Example: [".gitignore", ".dockerignore"].
    #[serde(default)]
    pub local_ignore_files: Vec<String>,

    /// Paths to global ignore files.
    #[serde(default)]
    pub global_ignore_files: Vec<String>,

    /// 0 or absent = auto (num_cpus).
    #[serde(default)]
    pub workers: usize,

    /// Service run interval in seconds (for `install`). Defaults to 6 hours.
    #[serde(default)]
    pub service_interval_seconds: Option<u64>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct KnownPattern {
    pub directory: String,
    pub sentinel: String,
}

/// Fully-resolved config with absolute paths and defaults applied.
#[derive(Debug, Clone)]
pub struct Config {
    pub scan_paths: Vec<PathBuf>,
    pub exclude_paths: Vec<PathBuf>,
    pub extra_sentinels: Vec<(String, String)>,
    pub cache_paths: Vec<PathBuf>,
    pub local_ignore_files: Vec<String>,
    pub global_ignore_files: Vec<PathBuf>,
    pub workers: usize,
    pub service_interval_seconds: u64,
}

impl Config {
    pub fn load(path: Option<&PathBuf>) -> Result<Self> {
        let raw = if let Some(p) = path {
            Self::read_raw(p)?
        } else {
            let default_path = paths::config_file()?;
            if default_path.exists() {
                Self::read_raw(&default_path)?
            } else {
                RawConfig::default()
            }
        };
        Self::from_raw(raw)
    }

    fn read_raw(path: &PathBuf) -> Result<RawConfig> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("failed to read config: {}", path.display()))?;
        toml::from_str(&text).with_context(|| format!("failed to parse config: {}", path.display()))
    }

    pub fn from_raw(raw: RawConfig) -> Result<Self> {
        let home = paths::home()?;

        let scan_paths = if raw.scan_paths.is_empty() {
            vec![home.clone()]
        } else {
            raw.scan_paths
                .iter()
                .map(|p| paths::expand(p))
                .collect::<Result<Vec<_>>>()?
        };

        // Default exclude_paths: macOS system directories where dev artefacts
        // don't live. Skipping these speeds up walking ~/.
        let mut exclude_paths: Vec<PathBuf> = vec![
            home.join(".Trash"),
            home.join("Library"),
            home.join("Applications"),
            home.join("Downloads"),
            home.join("Music"),
            home.join("Pictures"),
        ];
        for p in &raw.exclude_paths {
            exclude_paths.push(paths::expand(p)?);
        }

        let extra_sentinels: Vec<(String, String)> = raw
            .known_patterns
            .into_iter()
            .map(|kp| (kp.directory, kp.sentinel))
            .collect();

        // Merge built-in + user cache_paths, drop disabled ones.
        let disabled: std::collections::HashSet<PathBuf> = raw
            .disabled_cache_paths
            .iter()
            .filter_map(|s| paths::expand(s).ok())
            .collect();
        let mut cache_paths: Vec<PathBuf> = Vec::new();
        for p in crate::sentinels::BUILTIN_CACHE_PATHS {
            let expanded = paths::expand(p)?;
            if !disabled.contains(&expanded) {
                cache_paths.push(expanded);
            }
        }
        for p in &raw.cache_paths {
            cache_paths.push(paths::expand(p)?);
        }

        let global_ignore_files = raw
            .global_ignore_files
            .iter()
            .map(|p| paths::expand(p))
            .collect::<Result<Vec<_>>>()?;

        let workers = if raw.workers == 0 {
            num_cpus::get()
        } else {
            raw.workers
        };

        Ok(Config {
            scan_paths,
            exclude_paths,
            extra_sentinels,
            cache_paths,
            local_ignore_files: raw.local_ignore_files,
            global_ignore_files,
            workers,
            service_interval_seconds: raw.service_interval_seconds.unwrap_or(6 * 3600),
        })
    }
}
