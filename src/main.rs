mod cli;
mod config;
mod ignore_layers;
mod output;
mod paths;
mod scanner;
mod sentinels;
mod service;
mod state;
mod tmutil;

use anyhow::Result;
use clap::Parser;
use console::style;

use crate::cli::{Cli, Command};

fn main() {
    if let Err(e) = run() {
        output::error(format!("{e:#}"));
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse();
    let config = config::Config::load(cli.config.as_ref())?;
    let verbose = cli.verbose;

    match cli.command {
        Command::Scan(args) => cmd_scan(&config, verbose, args),
        Command::List => cmd_list(),
        Command::Reset(args) => cmd_reset(args),
        Command::Install(args) => cmd_install(&config, args, cli.config.as_deref()),
        Command::Uninstall => service::uninstall(),
    }
}

fn cmd_scan(config: &config::Config, verbose: bool, args: cli::ScanArgs) -> Result<()> {
    let opts = scanner::ScanOptions {
        dry_run: args.dry_run,
        verbose,
        cli_scan_paths: args.scan_path,
        cli_exclude_paths: args.exclude_path,
        cli_local_ignores: args.local_ignore,
        cli_global_ignores: args.global_ignore,
        cli_workers: args.workers,
    };

    let report = scanner::run_scan(config, &opts)?;

    println!();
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
        println!(
            "  {} {} {}",
            marker,
            style(path.display()).bold(),
            style(format!(
                "[{}] {}",
                record.reason,
                record.added_at.format("%Y-%m-%d %H:%M")
            ))
            .dim()
        );
    }
    Ok(())
}

fn cmd_reset(args: cli::ResetArgs) -> Result<()> {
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
            println!(
                "  {} {}",
                style("would remove").cyan(),
                style(path.display()).bold()
            );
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
                output::error(format!("{e}"));
            }
        }
    }

    if !args.dry_run {
        state.save()?;
    }

    println!();
    if args.dry_run {
        let mut msg = format!("dry-run: would remove {would_remove}, already gone {missing}");
        if failures > 0 {
            msg.push_str(&format!(", errors {failures}"));
        }
        output::info(msg);
    } else {
        output::success(format!(
            "removed {}, already gone {}, failed {}",
            removed, missing, failures
        ));
    }
    Ok(())
}

fn cmd_install(
    config: &config::Config,
    args: cli::InstallArgs,
    config_path: Option<&std::path::Path>,
) -> Result<()> {
    let interval = args.interval.unwrap_or(config.service_interval_seconds);
    service::install(interval, config_path)
}
