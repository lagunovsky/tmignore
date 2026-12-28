use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "tmignore",
    version,
    about = "Exclude development dependency directories from Time Machine",
    long_about = None,
)]
pub struct Cli {
    /// Path to config.toml (defaults to ~/.config/tmignore/config.toml).
    #[arg(long, global = true)]
    pub config: Option<PathBuf>,

    /// Verbose output (show skipped, sizes, diagnostic messages).
    #[arg(short, long, global = true)]
    pub verbose: bool,

    /// Machine-readable output: NDJSON events for `scan`, a JSON document
    /// for `list` and `status`. Used by the menu bar app.
    #[arg(long, global = true)]
    pub json: bool,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Scan configured paths and exclude matching directories from Time Machine.
    Scan(ScanArgs),

    /// Check only the given folders and the folders directly in them, by the
    /// same rules as a scan. Used by the menu bar app between scans.
    Check(CheckArgs),

    /// Exclude folders by hand, now and on every scan (kept in `cache_paths`).
    Add(FolderArgs),

    /// Put folders added by hand back into backups.
    Remove(FolderArgs),

    /// Show all exclusions previously recorded by tmignore.
    List,

    /// Remove all Time Machine exclusions that tmignore created.
    Reset(ResetArgs),

    /// Install a `LaunchAgent` that runs `scan` periodically.
    Install(InstallArgs),

    /// Remove the installed `LaunchAgent`.
    Uninstall,

    /// Show the last scan, the number of recorded exclusions and file locations.
    Status,

    /// Read or change config.toml.
    #[command(subcommand)]
    Config(ConfigCommand),
}

#[derive(Debug, Subcommand)]
pub enum ConfigCommand {
    /// Print the config file path.
    Path,

    /// Print the effective config (defaults applied) as JSON.
    Show,

    /// Set a top-level key to a JSON value, keeping the file's comments and
    /// formatting, e.g. `tmignore config set service_interval_seconds 3600`
    /// or `tmignore config set local_ignore_files '[".gitignore"]'`.
    Set {
        key: String,
        /// JSON value; `null` removes the key.
        value: String,
    },
}

#[derive(Debug, Parser)]
pub struct ScanArgs {
    /// Don't call tmutil — just print what would be excluded.
    #[arg(long)]
    pub dry_run: bool,

    /// Override worker count (default: auto / `num_cpus`).
    #[arg(long)]
    pub workers: Option<usize>,

    /// Limit scan to these paths (repeatable). Overrides config.
    #[arg(long = "scan-path", value_name = "PATH")]
    pub scan_path: Vec<PathBuf>,

    /// Skip these paths during scan (repeatable). Added to config exclusions.
    #[arg(long = "exclude-path", value_name = "PATH")]
    pub exclude_path: Vec<PathBuf>,

    /// Local ignore filenames to honor (repeatable), e.g. `.gitignore`.
    #[arg(long = "local-ignore", value_name = "NAME")]
    pub local_ignore: Vec<String>,

    /// Paths to global ignore files (repeatable), gitignore-style syntax.
    #[arg(long = "global-ignore", value_name = "PATH")]
    pub global_ignore: Vec<PathBuf>,
}

#[derive(Debug, Parser)]
pub struct CheckArgs {
    /// Without any, reads NUL-separated paths from standard input.
    #[arg(value_name = "FOLDER")]
    pub folders: Vec<PathBuf>,
}

#[derive(Debug, Parser)]
pub struct FolderArgs {
    #[arg(required = true, value_name = "FOLDER")]
    pub folders: Vec<PathBuf>,
}

#[derive(Debug, Parser)]
pub struct ResetArgs {
    /// Preview what would be unexcluded without calling tmutil.
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Debug, Parser)]
pub struct InstallArgs {
    /// Run interval in seconds. Overrides config `service_interval_seconds`.
    #[arg(long)]
    pub interval: Option<u64>,
}
