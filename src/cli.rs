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

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Scan configured paths and exclude matching directories from Time Machine.
    Scan(ScanArgs),

    /// Show all exclusions previously recorded by tmignore.
    List,

    /// Remove all Time Machine exclusions that tmignore created.
    Reset(ResetArgs),

    /// Install a LaunchAgent that runs `scan` periodically.
    Install(InstallArgs),

    /// Remove the installed LaunchAgent.
    Uninstall,
}

#[derive(Debug, Parser)]
pub struct ScanArgs {
    /// Don't call tmutil — just print what would be excluded.
    #[arg(long)]
    pub dry_run: bool,

    /// Override worker count (default: auto / num_cpus).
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
