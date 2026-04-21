use console::{Alignment, Style, pad_str, style};
use std::path::Path;

/// Reason why a path became an exclusion candidate.
#[derive(Debug, Clone)]
pub enum Reason {
    /// Sentinel match: e.g. `node_modules/` next to `package.json`.
    Sentinel { sentinel: String },
    /// Unconditional system cache (~/.cargo/registry etc.).
    Cache,
    /// Explicit pattern from `.tmignore`.
    Tmignore,
    /// Pattern from an external ignore file (local or global).
    ExternalIgnore { source: String },
}

impl Reason {
    pub fn short(&self) -> String {
        match self {
            Reason::Sentinel { sentinel } => format!("sentinel:{sentinel}"),
            Reason::Cache => "cache".to_string(),
            Reason::Tmignore => "tmignore".to_string(),
            Reason::ExternalIgnore { source } => format!("ignore:{source}"),
        }
    }

    pub fn label(&self) -> String {
        let s = match self {
            Reason::Sentinel { sentinel } => Style::new().cyan().apply_to(format!("[{sentinel}]")),
            Reason::Cache => Style::new().magenta().apply_to("[cache]".to_string()),
            Reason::Tmignore => Style::new().yellow().apply_to("[.tmignore]".to_string()),
            Reason::ExternalIgnore { source } => {
                Style::new().blue().apply_to(format!("[{source}]"))
            }
        };
        s.to_string()
    }
}

pub fn success(msg: impl AsRef<str>) {
    println!("{} {}", style("✓").green().bold(), msg.as_ref());
}

pub fn info(msg: impl AsRef<str>) {
    println!("{} {}", style("→").cyan(), msg.as_ref());
}

pub fn warn(msg: impl AsRef<str>) {
    println!("{} {}", style("!").yellow().bold(), msg.as_ref());
}

pub fn error(msg: impl AsRef<str>) {
    eprintln!("{} {}", style("✗").red().bold(), msg.as_ref());
}

pub fn dim(msg: impl AsRef<str>) {
    println!("  {}", style(msg.as_ref()).dim());
}

/// Human-readable size in binary units (KB/MB/GB/TB, base 1024).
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
        _ => style(path.display().to_string()).bold(),
    };

    println!("  {reason_col}  {action_col}  {size_col}  {path_styled}");
}
