use anyhow::{Context, Result};
use ignore::Match;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use std::path::{Path, PathBuf};

/// One layer of ignore rules: the directory patterns are relative to, plus
/// the rules themselves. `source` is a human-readable origin (".tmignore",
/// ".gitignore", "<global:/path/.dockerignore>").
#[derive(Debug, Clone)]
pub struct IgnoreLayer {
    pub root: PathBuf,
    pub gitignore: Gitignore,
    pub source: String,
}

/// Result of matching a path against the stack of ignore layers.
#[derive(Debug, Clone)]
pub enum MatchResult {
    None,
    Ignore(String), // source
    Whitelist,
}

impl MatchResult {
    pub fn is_whitelist(&self) -> bool {
        matches!(self, MatchResult::Whitelist)
    }
}

/// The full set of ignore layers: global (from config), local (.tmignore +
/// external local-ignore files discovered during the walk).
pub struct IgnoreHierarchy {
    pub global: Vec<IgnoreLayer>,
    /// External local files (.gitignore, .dockerignore, etc.) — no .tmignore.
    pub local_external: Vec<IgnoreLayer>,
    /// .tmignore layers. Applied last → highest priority.
    pub tmignore: Vec<IgnoreLayer>,
}

impl IgnoreHierarchy {
    /// Match a path against the whole layer stack. Application order:
    /// global → `local_external` → tmignore. Last match wins, so .tmignore
    /// effectively overrides everything else.
    pub fn matched(&self, path: &Path, is_dir: bool) -> MatchResult {
        let mut result = MatchResult::None;
        let groups = [&self.global, &self.local_external, &self.tmignore];
        for group in groups {
            for layer in group {
                if !path.starts_with(&layer.root) {
                    continue;
                }
                match layer.gitignore.matched(path, is_dir) {
                    Match::Ignore(_) => result = MatchResult::Ignore(layer.source.clone()),
                    Match::Whitelist(_) => result = MatchResult::Whitelist,
                    Match::None => {}
                }
            }
        }
        result
    }
}

/// Build a layer from a file on disk. Root is the file's directory (same
/// convention as .gitignore in git).
pub fn load_local_ignore_file(path: &Path, source: &str) -> Result<IgnoreLayer> {
    let root = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("ignore file has no parent: {}", path.display()))?
        .to_path_buf();
    let mut builder = GitignoreBuilder::new(&root);
    if let Some(err) = builder.add(path) {
        return Err(anyhow::anyhow!(
            "failed to parse ignore file {}: {err}",
            path.display()
        ));
    }
    let gitignore = builder
        .build()
        .with_context(|| format!("failed to build ignore from {}", path.display()))?;
    Ok(IgnoreLayer {
        root,
        gitignore,
        source: source.to_string(),
    })
}

/// Build a layer from a global ignore file (analogous to git's
/// `core.excludesFile`). Rooted at the filesystem root so patterns apply to
/// every scan path, including ones outside $HOME; anchored patterns
/// (`/foo/bar`) therefore match absolute paths.
pub fn load_global_ignore_file(path: &Path) -> Result<Option<IgnoreLayer>> {
    if !path.exists() {
        return Ok(None);
    }
    let root = PathBuf::from("/");
    let mut builder = GitignoreBuilder::new(&root);
    if let Some(err) = builder.add(path) {
        return Err(anyhow::anyhow!(
            "failed to parse global ignore {}: {err}",
            path.display()
        ));
    }
    let gitignore = builder
        .build()
        .with_context(|| format!("failed to build global ignore from {}", path.display()))?;
    let source = format!("global:{}", path.display());
    Ok(Some(IgnoreLayer {
        root,
        gitignore,
        source,
    }))
}
