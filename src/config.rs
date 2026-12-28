use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::paths;

/// Raw TOML representation of the config. All fields optional — defaults are
/// applied after loading via `Config::from_raw`.
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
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
    /// Example: `[".gitignore", ".dockerignore"]`.
    #[serde(default)]
    pub local_ignore_files: Vec<String>,

    /// Paths to global ignore files.
    #[serde(default)]
    pub global_ignore_files: Vec<String>,

    /// 0 or absent = auto (`num_cpus`).
    #[serde(default)]
    pub workers: usize,

    /// Service run interval in seconds (for `install`). Defaults to 6 hours.
    #[serde(default)]
    pub service_interval_seconds: Option<u64>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct KnownPattern {
    pub directory: String,
    pub sentinel: String,
}

/// Fully-resolved config with absolute paths and defaults applied.
#[derive(Debug, Clone, Serialize)]
pub struct Config {
    pub scan_paths: Vec<PathBuf>,
    pub exclude_paths: Vec<PathBuf>,
    pub extra_sentinels: Vec<(String, String)>,
    /// Built-in and user cache paths together.
    pub cache_paths: Vec<PathBuf>,
    /// The part of `cache_paths` that comes from the config file.
    pub user_cache_paths: Vec<PathBuf>,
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

    fn read_raw(path: &std::path::Path) -> Result<RawConfig> {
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
                .map(|p| paths::expand(p, &home))
                .collect()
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
            exclude_paths.push(paths::expand(p, &home));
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
            .map(|s| paths::expand(s, &home))
            .collect();
        let mut cache_paths: Vec<PathBuf> = Vec::new();
        for p in crate::sentinels::BUILTIN_CACHE_PATHS {
            let expanded = paths::expand(p, &home);
            if !disabled.contains(&expanded) {
                cache_paths.push(expanded);
            }
        }
        let user_cache_paths: Vec<PathBuf> = raw
            .cache_paths
            .iter()
            .map(|p| paths::expand(p, &home))
            .collect();
        cache_paths.extend(user_cache_paths.iter().cloned());

        let global_ignore_files = raw
            .global_ignore_files
            .iter()
            .map(|p| paths::expand(p, &home))
            .collect();

        let workers = if raw.workers == 0 {
            num_cpus::get()
        } else {
            raw.workers
        };

        Ok(Self {
            scan_paths,
            exclude_paths,
            extra_sentinels,
            cache_paths,
            user_cache_paths,
            local_ignore_files: raw.local_ignore_files,
            global_ignore_files,
            workers,
            service_interval_seconds: raw.service_interval_seconds.unwrap_or(6 * 3600),
        })
    }
}

/// Top-level keys `config set` accepts — the fields of `RawConfig`.
const KEYS: &[&str] = &[
    "scan_paths",
    "exclude_paths",
    "known_patterns",
    "cache_paths",
    "disabled_cache_paths",
    "local_ignore_files",
    "global_ignore_files",
    "workers",
    "service_interval_seconds",
];

/// Set (or with `null`, remove) a top-level key in the config file, editing
/// it in place so comments and formatting survive.
pub fn set_key(path: &std::path::Path, key: &str, value: &serde_json::Value) -> Result<()> {
    if !KEYS.contains(&key) {
        anyhow::bail!("unknown config key `{key}` (known: {})", KEYS.join(", "));
    }
    edit_file(path, |doc| {
        if value.is_null() {
            doc.remove(key);
        } else {
            doc.insert(key, json_to_item(value)?);
        }
        Ok(())
    })
    .with_context(|| format!("cannot set `{key}` to {value}"))
}

/// Adds a folder to `cache_paths`, unless it is there already.
pub fn add_cache_path(path: &std::path::Path, folder: &std::path::Path) -> Result<()> {
    let home = paths::home()?;
    let entry = paths::to_config(folder)?;
    edit_file(path, |doc| {
        let item = doc
            .entry("cache_paths")
            .or_insert_with(|| toml_edit::value(toml_edit::Array::new()));
        let array = item
            .as_array_mut()
            .context("`cache_paths` in the config is not a list")?;
        if !array.iter().any(|v| names(v.as_str(), folder, &home)) {
            push_in_style(array, &entry);
        }
        Ok(())
    })
}

/// Takes a folder off `cache_paths`.
pub fn remove_cache_path(path: &std::path::Path, folder: &std::path::Path) -> Result<()> {
    let home = paths::home()?;
    edit_file(path, |doc| {
        if let Some(array) = doc
            .get_mut("cache_paths")
            .and_then(toml_edit::Item::as_array_mut)
        {
            array.retain(|v| !names(v.as_str(), folder, &home));
        }
        Ok(())
    })
}

/// Whether `remove_cache_path` can take this folder off the list, and if not,
/// where its exclusion comes from.
pub fn check_removable(path: &std::path::Path, folder: &std::path::Path) -> Result<()> {
    let home = paths::home()?;
    let raw = if path.exists() {
        Config::read_raw(path)?
    } else {
        RawConfig::default()
    };
    if raw
        .cache_paths
        .iter()
        .any(|e| names(Some(e), folder, &home))
    {
        return Ok(());
    }
    let pattern = raw.cache_paths.iter().find(|e| {
        paths::expand_glob(&paths::expand(e, &home))
            .iter()
            .any(|p| p == folder)
    });
    match pattern {
        Some(pattern) => anyhow::bail!(
            "{} is excluded by the pattern `{pattern}` in {}; change it there",
            folder.display(),
            path.display()
        ),
        None => anyhow::bail!(
            "{} was not added by hand; to keep it in backups, use a `!` pattern in .tmignore",
            folder.display()
        ),
    }
}

/// Whether a `cache_paths` entry is this very folder, not a pattern matching it.
fn names(entry: Option<&str>, folder: &std::path::Path, home: &std::path::Path) -> bool {
    entry.is_some_and(|e| {
        paths::expand(e, home) == folder || paths::to_config(folder).is_ok_and(|own| own == e)
    })
}

/// Appends to an array the way it is already written: on a line of its own
/// when the others are.
fn push_in_style(array: &mut toml_edit::Array, entry: &str) {
    let last = array.len().checked_sub(1).and_then(|i| array.get_mut(i));
    let mut value = toml_edit::Value::from(entry);
    if let Some(last) = last {
        let raw = |s: Option<&toml_edit::RawString>| {
            s.and_then(toml_edit::RawString::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let prefix = raw(last.decor().prefix());
        if let Some(line_start) = prefix.rfind('\n') {
            let suffix = raw(last.decor().suffix());
            last.decor_mut().set_suffix("");
            let indent = prefix.get(line_start..).unwrap_or_default();
            *value.decor_mut() = toml_edit::Decor::new(indent, suffix);
            array.push_formatted(value);
            return;
        }
    }
    array.push(value);
}

/// Edits the config file in place. The result must still parse as a config,
/// otherwise nothing is written.
fn edit_file(
    path: &std::path::Path,
    change: impl FnOnce(&mut toml_edit::DocumentMut) -> Result<()>,
) -> Result<()> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => {
            return Err(e).with_context(|| format!("failed to read config: {}", path.display()));
        }
    };
    let mut doc: toml_edit::DocumentMut = text
        .parse()
        .with_context(|| format!("failed to parse config: {}", path.display()))?;

    change(&mut doc)?;

    let new_text = doc.to_string();
    if new_text == text {
        return Ok(());
    }
    let raw: RawConfig = toml::from_str(&new_text).context("the config would not be valid")?;
    Config::from_raw(raw)?;

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, new_text)
        .with_context(|| format!("failed to write config: {}", tmp.display()))?;
    std::fs::rename(&tmp, path)
        .with_context(|| format!("failed to write config: {}", path.display()))?;
    Ok(())
}

fn json_to_item(value: &serde_json::Value) -> Result<toml_edit::Item> {
    use serde_json::Value as J;
    // An array of objects is TOML's `[[key]]` array of tables.
    if let J::Array(items) = value
        && !items.is_empty()
        && items.iter().all(J::is_object)
    {
        let mut tables = toml_edit::ArrayOfTables::new();
        for map in items.iter().filter_map(J::as_object) {
            let mut table = toml_edit::Table::new();
            for (k, v) in map {
                table.insert(k, toml_edit::Item::Value(json_to_value(v)?));
            }
            tables.push(table);
        }
        return Ok(toml_edit::Item::ArrayOfTables(tables));
    }
    Ok(toml_edit::Item::Value(json_to_value(value)?))
}

fn json_to_value(value: &serde_json::Value) -> Result<toml_edit::Value> {
    use serde_json::Value as J;
    Ok(match value {
        J::Bool(b) => (*b).into(),
        J::Number(n) => {
            if let Some(i) = n.as_i64() {
                i.into()
            } else {
                n.as_f64()
                    .ok_or_else(|| anyhow::anyhow!("unsupported number {n}"))?
                    .into()
            }
        }
        J::String(s) => s.as_str().into(),
        J::Array(items) => {
            let mut array = toml_edit::Array::new();
            for item in items {
                array.push(json_to_value(item)?);
            }
            toml_edit::Value::Array(array)
        }
        J::Object(map) => {
            let mut table = toml_edit::InlineTable::new();
            for (k, v) in map {
                table.insert(k, json_to_value(v)?);
            }
            toml_edit::Value::InlineTable(table)
        }
        J::Null => anyhow::bail!("null is only allowed as the whole value"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_config(name: &str, text: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "tmignore-config-{name}-{}.toml",
            std::process::id()
        ));
        std::fs::write(&path, text).unwrap();
        path
    }

    #[test]
    fn set_key_keeps_comments_and_adds_tables() {
        let path = temp_config("set", "# mine\nworkers = 4 # inline\n");
        set_key(&path, "service_interval_seconds", &serde_json::json!(3600)).unwrap();
        set_key(
            &path,
            "known_patterns",
            &serde_json::json!([{"directory": "out", "sentinel": "x.json"}]),
        )
        .unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# mine\nworkers = 4 # inline\n"));
        assert!(text.contains("service_interval_seconds = 3600"));
        assert!(text.contains("[[known_patterns]]"));
        let raw: RawConfig = toml::from_str(&text).unwrap();
        assert_eq!(raw.known_patterns.len(), 1);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn set_key_rejects_unknown_keys_and_bad_values() {
        let path = temp_config("reject", "workers = 4\n");
        assert!(set_key(&path, "bogus", &serde_json::json!(1)).is_err());
        assert!(set_key(&path, "workers", &serde_json::json!("many")).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "workers = 4\n");
        set_key(&path, "workers", &serde_json::Value::Null).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "");
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn folders_are_added_and_removed_in_place() {
        let text = "# mine\ncache_paths = [\n  \"~/models\", # weights\n  \"/opt/*/out\"\n]\n";
        let path = temp_config("folders", text);
        let own = paths::home().unwrap().join("a [1]");
        add_cache_path(&path, &own).unwrap();
        add_cache_path(&path, &own).unwrap();
        // Already listed, written differently
        add_cache_path(&path, &paths::home().unwrap().join("models")).unwrap();

        let added = std::fs::read_to_string(&path).unwrap();
        assert!(added.starts_with("# mine\ncache_paths = [\n  \"~/models\", # weights\n"));
        assert!(
            added.ends_with("\n  \"/opt/*/out\",\n  \"~/a [[]1[]]\"\n]\n"),
            "{added}"
        );
        assert!(check_removable(&path, &own).is_ok());
        assert!(check_removable(&path, std::path::Path::new("/opt/x")).is_err());

        remove_cache_path(&path, &own).unwrap();
        let raw = Config::read_raw(&path).unwrap();
        assert_eq!(raw.cache_paths, ["~/models", "/opt/*/out"]);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn the_first_folder_goes_before_tables() {
        let text = "[[known_patterns]]\ndirectory = \"out\"\nsentinel = \"x.json\"\n";
        let path = temp_config("first", text);
        add_cache_path(&path, std::path::Path::new("/data/raw")).unwrap();
        let raw = Config::read_raw(&path).unwrap();
        assert_eq!(raw.cache_paths, ["/data/raw"]);
        assert_eq!(raw.known_patterns.len(), 1);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn globs_expand_against_the_file_system() {
        let root = std::env::temp_dir().join(format!("tmignore-glob-{}", std::process::id()));
        for dir in [
            "IDEA2026.3/plugins",
            "WebStorm2026.3/plugins",
            "WebStorm2026.3/other",
            "Toolbox",
        ] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        let found = paths::expand_glob(&root.join("*/plugins"));
        assert_eq!(
            found,
            vec![
                root.join("IDEA2026.3/plugins"),
                root.join("WebStorm2026.3/plugins")
            ]
        );
        let braces = paths::expand_glob(&root.join("{IDEA,WebStorm}2026.3"));
        assert_eq!(braces.len(), 2);
        // No wildcard: returned as is, even when missing
        assert_eq!(
            paths::expand_glob(&root.join("missing")),
            vec![root.join("missing")]
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn keys_after_a_table_are_not_lost_silently() {
        let text =
            "[[known_patterns]]\ndirectory = \"out\"\nsentinel = \"x\"\ncache_paths = [\"~/a\"]\n";
        assert!(toml::from_str::<RawConfig>(text).is_err());
        assert!(toml::from_str::<RawConfig>("wokers = 2\n").is_err());
    }

    #[test]
    fn tilde_expands_only_at_the_start() {
        let home = paths::home().unwrap();
        assert_eq!(paths::expand("~", &home), home);
        assert_eq!(paths::expand("~/x", &home), home.join("x"));
        assert_eq!(paths::expand("/a/~/b", &home), PathBuf::from("/a/~/b"));
        assert_eq!(paths::expand("~other/x", &home), PathBuf::from("~other/x"));
    }
}
