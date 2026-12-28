mod check;
mod cli;
mod config;
mod ignore_layers;
mod manual;
mod output;
mod paths;
mod scanner;
mod sentinels;
mod service;
mod state;
mod tmutil;

use std::process::ExitCode;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use clap::Parser;
use console::style;
use serde_json::json;

use crate::cli::{Cli, Command};

/// Exit code when another scan holds the lock (`EX_TEMPFAIL`).
const EXIT_BUSY: u8 = 75;

/// How long to wait for the scan lock when only a `check` may hold it, which
/// takes a fraction of a second. A scan keeps it longer.
const CHECK_TIME: Duration = Duration::from_secs(2);

#[derive(Debug)]
struct Busy;

impl std::fmt::Display for Busy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("another tmignore scan is already running")
    }
}

impl std::error::Error for Busy {}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            output::error(format!("{e:#}"));
            if e.is::<Busy>() {
                ExitCode::from(EXIT_BUSY)
            } else {
                ExitCode::FAILURE
            }
        }
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse();
    output::set_json(cli.json);
    // Loaded per command: `config set` must work even when the current file
    // doesn't parse — that's how a broken value gets fixed.
    let load = || config::Config::load(cli.config.as_ref());

    match &cli.command {
        Command::Scan(args) => cmd_scan(&load()?, cli.verbose, args),
        Command::Check(args) => cmd_check(&load, args),
        Command::Add(args) => manual::add(&args.folders, &config_path(&cli)?),
        Command::Remove(args) => {
            let _lock = acquire_scan_lock(CHECK_TIME)?;
            manual::remove(&args.folders, &config_path(&cli)?)
        }
        Command::List => cmd_list(),
        Command::Reset(args) => cmd_reset(args),
        Command::Install(args) => cmd_install(&load()?, args, cli.config.as_deref()),
        Command::Uninstall => service::uninstall(),
        Command::Status => cmd_status(&load()?),
        Command::Config(cmd) => cmd_config(cmd, &config_path(&cli)?),
    }
}

/// The config file to edit: `--config`, or the default one.
fn config_path(cli: &Cli) -> Result<std::path::PathBuf> {
    match &cli.config {
        Some(path) => Ok(path.clone()),
        None => paths::config_file(),
    }
}

/// Held for the whole scan, so the `LaunchAgent`, the app and a manual run
/// never write exclusions and state.json at the same time. Gives up once
/// `patience` runs out.
fn acquire_scan_lock(patience: Duration) -> Result<std::fs::File> {
    let file = paths::open_lock_file("scan.lock")?;
    let started = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(std::fs::TryLockError::WouldBlock) if started.elapsed() < patience => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(std::fs::TryLockError::WouldBlock) => return Err(Busy.into()),
            Err(std::fs::TryLockError::Error(e)) => {
                return Err(e).context("failed to lock scan.lock");
            }
        }
    }
}

fn cmd_check(load: &dyn Fn() -> Result<config::Config>, args: &cli::CheckArgs) -> Result<()> {
    let folders = if args.folders.is_empty() {
        paths::read_nul_separated(std::io::stdin().lock())?
    } else {
        scanner::absolutize(&args.folders)?
    };
    let _lock = acquire_scan_lock(Duration::ZERO)?;
    // Read under the lock: `remove` holds it while it takes a folder off the list
    let report = check::run(&load()?, &folders)?;

    if output::is_json() {
        let excluded: Vec<_> = report
            .excluded
            .iter()
            .map(|(path, reason)| json!({"path": path, "reason": reason.short()}))
            .collect();
        output::json_line(&json!({
            "excluded": excluded,
            "failures": failures_json(&report.failures),
        }));
        return Ok(());
    }
    for (_, error) in &report.failures {
        output::error(error);
    }
    output::success(format!("excluded {} new", report.excluded.len()));
    Ok(())
}

fn failures_json(failures: &[(std::path::PathBuf, String)]) -> Vec<serde_json::Value> {
    failures
        .iter()
        .map(|(path, error)| json!({"path": path, "error": error}))
        .collect()
}

fn cmd_scan(config: &config::Config, verbose: bool, args: &cli::ScanArgs) -> Result<()> {
    let opts = scanner::ScanOptions {
        dry_run: args.dry_run,
        verbose,
        cli_scan_paths: args.scan_path.clone(),
        cli_exclude_paths: args.exclude_path.clone(),
        cli_local_ignores: args.local_ignore.clone(),
        cli_global_ignores: args.global_ignore.clone(),
        cli_workers: args.workers,
    };

    let _lock = if opts.dry_run {
        None
    } else {
        Some(acquire_scan_lock(CHECK_TIME)?)
    };
    let report = scanner::run_scan(config, &opts)?;

    if output::is_json() {
        let excluded: Vec<_> = report
            .excluded
            .iter()
            .map(|(path, reason, size)| json!({"path": path, "reason": reason.short(), "bytes": size}))
            .collect();
        output::json_line(&json!({
            "event": "done",
            "dry_run": opts.dry_run,
            "duration_secs": report.duration.as_secs_f64(),
            "visited_dirs": report.visited,
            "excluded": excluded,
            "bytes_new": report.total_bytes,
            "already_excluded": report.already_excluded,
            "bytes_already": report.total_already_bytes,
            "failures": failures_json(&report.failures),
        }));
        return Ok(());
    }

    output::blank();
    let total_str = output::format_bytes(report.total_bytes);
    let already_str = output::format_bytes(report.total_already_bytes);
    if opts.dry_run {
        output::info(format!(
            "dry-run: would exclude {} ({}), already excluded {} ({})",
            style(report.excluded.len()).green().bold(),
            style(&total_str).green().bold(),
            style(report.already_excluded).dim(),
            style(&already_str).dim(),
        ));
    } else {
        output::success(format!(
            "excluded {} new ({}), {} already excluded ({})",
            style(report.excluded.len()).green().bold(),
            style(&total_str).green().bold(),
            report.already_excluded,
            style(&already_str).dim(),
        ));
    }
    if !report.failures.is_empty() {
        output::warn(format!("{} failures", report.failures.len()));
    }
    Ok(())
}

fn cmd_list() -> Result<()> {
    let state = state::State::load()?;
    if output::is_json() {
        let items: Vec<_> = state
            .exclusions
            .iter()
            .map(|(path, record)| {
                json!({
                    "path": path,
                    "reason": record.reason,
                    "added_at": record.added_at,
                    "excluded": tmutil::is_excluded(path).unwrap_or(false),
                    "exists": path.exists(),
                })
            })
            .collect();
        output::json_line(&json!(items));
        return Ok(());
    }
    if state.exclusions.is_empty() {
        output::info("no exclusions recorded by tmignore");
        return Ok(());
    }
    output::info(format!(
        "{} exclusions recorded",
        style(state.exclusions.len()).bold()
    ));
    for (path, record) in &state.exclusions {
        // Check current TM status — a state entry doesn't guarantee the
        // exclusion is still there (the directory could have been deleted
        // and recreated, losing the xattr).
        let still_excluded = tmutil::is_excluded(path).unwrap_or(false);
        let marker = if still_excluded {
            style("✓").green()
        } else {
            style("?").yellow()
        };
        output::line(format!(
            "  {} {} {}",
            marker,
            style(path.display()).bold(),
            style(format!(
                "[{}] {}",
                record.reason,
                record.added_at.format("%Y-%m-%d %H:%M")
            ))
            .dim()
        ));
    }
    Ok(())
}

fn cmd_reset(args: &cli::ResetArgs) -> Result<()> {
    let _lock = state::lock()?;
    let mut state = state::State::load()?;
    if state.exclusions.is_empty() {
        output::info("no exclusions recorded by tmignore");
        return Ok(());
    }

    let paths: Vec<_> = state.exclusions.keys().cloned().collect();
    let mut removed = 0usize;
    let mut missing = 0usize;
    let mut failures = 0usize;
    let mut would_remove = 0usize;

    for path in paths {
        // A deleted path takes its xattr with it — drop the record.
        if !path.exists() {
            missing += 1;
            if args.dry_run {
                output::dim(format!("{} (path no longer exists)", path.display()));
            } else {
                state.remove(&path);
            }
            continue;
        }

        let excluded_now = match tmutil::is_excluded(&path) {
            Ok(v) => v,
            Err(e) => {
                // Can't tell whether the exclusion is still there (e.g. no
                // permission) — keep the record and report.
                failures += 1;
                output::error(format!("{e:#}"));
                continue;
            }
        };
        if !excluded_now {
            missing += 1;
            if args.dry_run {
                output::dim(format!("{} (already not excluded)", path.display()));
            } else {
                state.remove(&path);
            }
            continue;
        }

        if args.dry_run {
            would_remove += 1;
            output::line(format!(
                "  {} {}",
                style("would remove").cyan(),
                style(path.display()).bold()
            ));
            continue;
        }

        match tmutil::remove_exclusion(&path) {
            Ok(()) => {
                removed += 1;
                state.remove(&path);
                output::success(format!("removed {}", path.display()));
            }
            Err(e) => {
                failures += 1;
                output::error(format!("{e:#}"));
            }
        }
    }

    if !args.dry_run {
        state.save()?;
    }

    output::blank();
    if args.dry_run {
        let errors = if failures > 0 {
            format!(", errors {failures}")
        } else {
            String::new()
        };
        output::info(format!(
            "dry-run: would remove {would_remove}, already gone {missing}{errors}"
        ));
    } else {
        output::success(format!(
            "removed {removed}, already gone {missing}, failed {failures}"
        ));
    }
    Ok(())
}

fn cmd_install(
    config: &config::Config,
    args: &cli::InstallArgs,
    config_path: Option<&std::path::Path>,
) -> Result<()> {
    let interval = args.interval.unwrap_or(config.service_interval_seconds);
    service::install(interval, config_path)
}

fn cmd_status(config: &config::Config) -> Result<()> {
    let state = state::State::load()?;
    let config_path = paths::config_file()?;
    let agent_plist = service::plist_path()?;
    if output::is_json() {
        output::json_line(&json!({
            "version": env!("CARGO_PKG_VERSION"),
            "config_path": config_path,
            "config_exists": config_path.exists(),
            "state_path": paths::state_file()?,
            "exclusions": state.exclusions.len(),
            "last_scan": state.last_scan,
            "interval_seconds": config.service_interval_seconds,
            "launch_agent_installed": agent_plist.exists(),
        }));
        return Ok(());
    }
    output::info(format!("tmignore {}", env!("CARGO_PKG_VERSION")));
    match &state.last_scan {
        Some(last) => output::info(format!(
            "last scan {} ({:.0}s): {} new ({}), {} already excluded ({}), {} failures",
            last.finished_at
                .with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M"),
            last.duration_secs,
            last.excluded_new,
            output::format_bytes(last.bytes_new),
            last.already_excluded,
            output::format_bytes(last.bytes_already),
            last.failures,
        )),
        None => output::info("no scan recorded yet"),
    }
    output::info(format!("{} exclusions recorded", state.exclusions.len()));
    output::info(format!(
        "LaunchAgent: {}",
        if agent_plist.exists() {
            "installed"
        } else {
            "not installed"
        }
    ));
    output::dim(format!("config: {}", config_path.display()));
    output::dim(format!("state:  {}", paths::state_file()?.display()));
    Ok(())
}

fn cmd_config(cmd: &cli::ConfigCommand, path: &std::path::PathBuf) -> Result<()> {
    match cmd {
        cli::ConfigCommand::Path => {
            output::data(path.display().to_string());
        }
        cli::ConfigCommand::Show => {
            let config = config::Config::load(Some(path).filter(|p| p.exists()))?;
            output::data(serde_json::to_string_pretty(&config)?);
        }
        cli::ConfigCommand::Set { key, value } => {
            let value: serde_json::Value = serde_json::from_str(value)
                .with_context(|| format!("value must be JSON, got `{value}`"))?;
            config::set_key(path, key, &value)?;
            output::success(format!("{key} updated in {}", path.display()));
        }
    }
    Ok(())
}
