//! Everything the CLI prints goes through here, so JSON mode can silence the
//! human-oriented output in one place.
#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the one module that prints"
)]

use console::{Alignment, Style, pad_str, style};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// JSON mode (`--json`): stdout carries only machine-readable output, so
/// the human-oriented messages below are dropped. Errors still go to stderr.
static JSON: AtomicBool = AtomicBool::new(false);

pub fn set_json(on: bool) {
    JSON.store(on, Ordering::Relaxed);
}

pub fn is_json() -> bool {
    JSON.load(Ordering::Relaxed)
}

/// Print one JSON value as a line on stdout (NDJSON) and flush, so a reader
/// on the other end of a pipe sees it immediately.
#[expect(
    clippy::let_underscore_must_use,
    reason = "the reader may have gone, and there is no one else to tell"
)]
pub fn json_line(value: &serde_json::Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{value}");
    let _ = out.flush();
}

/// Reason why a path became an exclusion candidate.
#[derive(Debug, Clone)]
pub enum Reason {
    /// Sentinel match: e.g. `node_modules/` next to `package.json`.
    Sentinel { sentinel: String },
    /// Unconditional system cache (~/.cargo/registry etc.).
    Cache,
    /// The user's own folder: `cache_paths` in the config, `tmignore add`.
    Manual,
    /// A directory marked with a `CACHEDIR.TAG` (Cache Directory Tagging
    /// Specification), as Cargo, Gradle, uv and others write.
    CacheTag,
    /// Explicit pattern from `.tmignore`.
    Tmignore,
    /// Pattern from an external ignore file (local or global).
    ExternalIgnore { source: String },
}

impl Reason {
    pub fn short(&self) -> String {
        match self {
            Self::Sentinel { sentinel } => format!("sentinel:{sentinel}"),
            Self::Cache => "cache".to_string(),
            Self::Manual => "manual".to_string(),
            Self::CacheTag => "cachedir-tag".to_string(),
            Self::Tmignore => "tmignore".to_string(),
            Self::ExternalIgnore { source } => format!("ignore:{source}"),
        }
    }

    pub fn label(&self) -> String {
        let s = match self {
            Self::Sentinel { sentinel } => Style::new().cyan().apply_to(format!("[{sentinel}]")),
            Self::Cache => Style::new().magenta().apply_to("[cache]".to_string()),
            Self::Manual => Style::new().magenta().apply_to("[manual]".to_string()),
            Self::CacheTag => Style::new()
                .magenta()
                .apply_to("[CACHEDIR.TAG]".to_string()),
            Self::Tmignore => Style::new().yellow().apply_to("[.tmignore]".to_string()),
            Self::ExternalIgnore { source } => Style::new().blue().apply_to(format!("[{source}]")),
        };
        s.to_string()
    }
}

pub fn success(msg: impl AsRef<str>) {
    if is_json() {
        return;
    }
    println!("{} {}", style("✓").green().bold(), msg.as_ref());
}

pub fn info(msg: impl AsRef<str>) {
    if is_json() {
        return;
    }
    println!("{} {}", style("→").cyan(), msg.as_ref());
}

pub fn warn(msg: impl AsRef<str>) {
    if is_json() {
        return;
    }
    println!("{} {}", style("!").yellow().bold(), msg.as_ref());
}

/// A plain line of human output (list rows, tables).
pub fn line(msg: impl AsRef<str>) {
    if is_json() {
        return;
    }
    println!("{}", msg.as_ref());
}

pub fn blank() {
    line("");
}

/// Output that is the command's result (a path, a JSON document): printed
/// in every mode.
pub fn data(msg: impl AsRef<str>) {
    println!("{}", msg.as_ref());
}

pub fn error(msg: impl AsRef<str>) {
    eprintln!("{} {}", style("✗").red().bold(), msg.as_ref());
}

pub fn dim(msg: impl AsRef<str>) {
    if is_json() {
        return;
    }
    println!("  {}", style(msg.as_ref()).dim());
}

/// Human-readable size in binary units (KB/MB/GB/TB, base 1024).
#[expect(
    clippy::cast_precision_loss,
    reason = "shown with at most two decimals; the lost bits are far below that"
)]
pub fn format_bytes(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;
    const TB: u64 = GB * 1024;
    if bytes >= TB {
        format!("{:.2} TB", bytes as f64 / TB as f64)
    } else if bytes >= GB {
        format!("{:.2} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.1} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.0} KB", bytes as f64 / KB as f64)
    } else {
        format!("{bytes} B")
    }
}

#[derive(Clone, Copy)]
pub enum Action {
    WouldExclude,
    Excluded,
    AlreadyExcluded,
}

// Column widths for the aligned exclusion table. Chosen empirically:
// - REASON fits `[build.gradle.kts]` and common sentinel names
// - ACTION fits `already excluded`
// - SIZE   fits `1023.9 MB` right-aligned
const REASON_WIDTH: usize = 20;
const ACTION_WIDTH: usize = 17;
const SIZE_WIDTH: usize = 10;

pub fn exclusion_line(path: &Path, reason: &Reason, size: Option<&str>, action: Action) {
    if is_json() {
        return;
    }
    let reason_str = reason.label();
    let reason_col = pad_str(&reason_str, REASON_WIDTH, Alignment::Left, None);

    let action_styled = match action {
        Action::WouldExclude => style("would exclude".to_string()).dim(),
        Action::Excluded => style("excluded".to_string()).green(),
        Action::AlreadyExcluded => style("already excluded".to_string()).dim(),
    }
    .to_string();
    let action_col = pad_str(&action_styled, ACTION_WIDTH, Alignment::Left, None);

    let size_text = size.unwrap_or("-");
    let size_styled = style(size_text.to_string()).dim().to_string();
    let size_col = pad_str(&size_styled, SIZE_WIDTH, Alignment::Right, None);

    let path_styled = match action {
        Action::AlreadyExcluded => style(path.display().to_string()).dim(),
        Action::WouldExclude | Action::Excluded => style(path.display().to_string()).bold(),
    };

    println!("  {reason_col}  {action_col}  {size_col}  {path_styled}");
}
