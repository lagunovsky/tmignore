use anyhow::{Context, Result};
use ignore::{WalkBuilder, WalkState};
use indicatif::{ProgressBar, ProgressStyle};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::config::Config;
use crate::ignore_layers::{
    IgnoreHierarchy, IgnoreLayer, MatchResult, load_global_ignore_file, load_local_ignore_file,
};
use crate::output::{self, Reason};
use crate::sentinels;
use crate::state::State;
use crate::tmutil;

#[derive(Debug, Default)]
pub struct ScanOptions {
    pub dry_run: bool,
    pub verbose: bool,
    pub cli_scan_paths: Vec<PathBuf>,
    pub cli_exclude_paths: Vec<PathBuf>,
    pub cli_local_ignores: Vec<String>,
    pub cli_global_ignores: Vec<PathBuf>,
    pub cli_workers: Option<usize>,
}

#[derive(Debug, Default)]
pub struct ScanReport {
    pub excluded: Vec<(PathBuf, Reason)>,
    pub already_excluded: usize,
    pub failures: Vec<(PathBuf, String)>,
    pub total_bytes: u64,
    pub total_already_bytes: u64,
}

/// Main entry point of the scanner. In dry_run mode tmutil is not called
/// and state.json is not written.
pub fn run_scan(config: &Config, opts: &ScanOptions) -> Result<ScanReport> {
    // Merge CLI overrides on top of config.
    let scan_paths = if !opts.cli_scan_paths.is_empty() {
        opts.cli_scan_paths.clone()
    } else {
        config.scan_paths.clone()
    };
    let mut exclude_paths = config.exclude_paths.clone();
    exclude_paths.extend(opts.cli_exclude_paths.iter().cloned());
    // Cache paths don't need to be walked — they are processed separately.
    exclude_paths.extend(config.cache_paths.iter().cloned());

    let local_ignore_names: Vec<String> = {
        let mut v = config.local_ignore_files.clone();
        v.extend(opts.cli_local_ignores.iter().cloned());
        v
    };
    let global_ignore_files: Vec<PathBuf> = {
        let mut v = config.global_ignore_files.clone();
        v.extend(opts.cli_global_ignores.iter().cloned());
        v
    };
    let workers = opts.cli_workers.unwrap_or(config.workers).max(1);

    // Global ignore files — load upfront.
    let mut global_layers: Vec<IgnoreLayer> = Vec::new();
    for gi_path in &global_ignore_files {
        match load_global_ignore_file(gi_path) {
            Ok(Some(layer)) => global_layers.push(layer),
            Ok(None) => output::dim(format!("global ignore not found: {}", gi_path.display())),
            Err(e) => output::warn(format!("{e}")),
        }
    }

    // Pass 1: collect local ignore files (.tmignore + local_ignore_names).
    let mut search_names: HashSet<String> = local_ignore_names.iter().cloned().collect();
    search_names.insert(".tmignore".to_string());

    let pb_index = make_spinner("Indexing ignore files");
    let ignore_files = collect_ignore_files(&scan_paths, &exclude_paths, &search_names, workers);
    pb_index.finish_and_clear();

    if opts.verbose {
        output::info(format!("found {} ignore files", ignore_files.len()));
    }

    // Build layers.
    let mut tmignore_layers: Vec<IgnoreLayer> = Vec::new();
    let mut local_external_layers: Vec<IgnoreLayer> = Vec::new();
    for file in ignore_files {
        let name = file
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let is_tmignore = name == ".tmignore";
        match load_local_ignore_file(&file, &name) {
            Ok(layer) => {
                if is_tmignore {
                    tmignore_layers.push(layer);
                } else {
                    local_external_layers.push(layer);
                }
            }
            Err(e) => output::warn(format!("{e}")),
        }
    }
    // Deterministic order — stable output and predictable overrides.
    tmignore_layers.sort_by(|a, b| a.root.cmp(&b.root));
    local_external_layers.sort_by(|a, b| a.root.cmp(&b.root));

    let hierarchy = Arc::new(IgnoreHierarchy {
        global: global_layers,
        local_external: local_external_layers,
        tmignore: tmignore_layers,
    });

    // Pass 2: main scan.
    let sentinel_map = Arc::new(sentinels::build_sentinel_map(&config.extra_sentinels));
    let exclude_set = Arc::new(exclude_paths.iter().cloned().collect::<HashSet<_>>());
    let candidates: Arc<Mutex<HashMap<PathBuf, Reason>>> = Arc::new(Mutex::new(HashMap::new()));
    let visited = Arc::new(AtomicU64::new(0));

    let pb_scan = make_counter_spinner("Scanning", visited.clone());
    {
        let ctx = ScanContext {
            exclude_set,
            sentinel_map,
            hierarchy: hierarchy.clone(),
            candidates: candidates.clone(),
            visited: visited.clone(),
            workers,
            verbose: opts.verbose,
            pb: pb_scan.clone(),
        };
        for sp in &scan_paths {
            scan_one(sp, &ctx);
        }
    }
    pb_scan.finish_and_clear();

    // Add cache_paths as candidates (if they exist and aren't whitelisted).
    {
        let mut cands = candidates.lock().unwrap();
        for cache in &config.cache_paths {
            if !cache.exists() {
                continue;
            }
            if hierarchy.matched(cache, true).is_whitelist() {
                if opts.verbose {
                    output::dim(format!("cache whitelisted: {}", cache.display()));
                }
                continue;
            }
            cands.entry(cache.clone()).or_insert(Reason::Cache);
        }
    }

    // Ctx is already dropped — the only remaining owner of candidates is Arc.
    let candidates: HashMap<PathBuf, Reason> = Arc::try_unwrap(candidates)
        .map_err(|arc| anyhow::anyhow!("candidates still has {} refs", Arc::strong_count(&arc)))?
        .into_inner()
        .expect("candidates mutex poisoned");

    output::info(format!(
        "visited {} dirs; {} candidates found",
        visited.load(Ordering::Relaxed),
        candidates.len()
    ));

    apply_exclusions(candidates, opts, workers)
}

struct ScanContext {
    exclude_set: Arc<HashSet<PathBuf>>,
    sentinel_map: Arc<HashMap<String, Vec<String>>>,
    hierarchy: Arc<IgnoreHierarchy>,
    candidates: Arc<Mutex<HashMap<PathBuf, Reason>>>,
    visited: Arc<AtomicU64>,
    workers: usize,
    verbose: bool,
    pb: ProgressBar,
}

fn scan_one(root: &Path, ctx: &ScanContext) {
    let walker = build_walker(root, ctx.workers).build_parallel();

    walker.run(|| {
        let exclude_set = ctx.exclude_set.clone();
        let sentinel_map = ctx.sentinel_map.clone();
        let hierarchy = ctx.hierarchy.clone();
        let candidates = ctx.candidates.clone();
        let visited = ctx.visited.clone();
        let verbose = ctx.verbose;
        let pb = ctx.pb.clone();

        Box::new(move |res| {
            let entry = match res {
                Ok(e) => e,
                Err(e) => {
                    if verbose {
                        // suspend() keeps the message from being garbled by
                        // the active spinner redraws.
                        pb.suspend(|| output::dim(format!("walk: {e}")));
                    }
                    return WalkState::Continue;
                }
            };

            let path = entry.path();
            let is_dir = entry
                .file_type()
                .map(|t| t.is_dir())
                .unwrap_or(false);

            if !is_dir {
                return WalkState::Continue;
            }

            visited.fetch_add(1, Ordering::Relaxed);

            // Skip the root and exclude paths.
            if exclude_set.contains(path) {
                return WalkState::Skip;
            }

            // Ignore hierarchy: tmignore has priority, order is
            // global → local_external → tmignore. Whitelist wins everything.
            match hierarchy.matched(path, true) {
                MatchResult::Whitelist => {
                    // Not a candidate, but keep descending — children may
                    // have more specific rules.
                    return WalkState::Continue;
                }
                MatchResult::Ignore(source) => {
                    let reason = if source == ".tmignore" {
                        Reason::Tmignore
                    } else {
                        Reason::ExternalIgnore { source }
                    };
                    insert_candidate(&candidates, path.to_path_buf(), reason);
                    return WalkState::Skip;
                }
                MatchResult::None => {}
            }

            // Sentinel check: directory name is in sentinel_map, and one of
            // the sentinel files lives in parent().
            if let Some(name) = path.file_name().and_then(|s| s.to_str())
                && let Some(sentinels) = sentinel_map.get(name)
                && let Some(parent) = path.parent()
            {
                for sentinel in sentinels {
                    if parent.join(sentinel).exists() {
                        insert_candidate(
                            &candidates,
                            path.to_path_buf(),
                            Reason::Sentinel {
                                sentinel: sentinel.clone(),
                            },
                        );
                        return WalkState::Skip;
                    }
                }
            }

            WalkState::Continue
        })
    });
}

fn insert_candidate(
    candidates: &Arc<Mutex<HashMap<PathBuf, Reason>>>,
    path: PathBuf,
    reason: Reason,
) {
    let mut guard = candidates.lock().unwrap();
    guard.entry(path).or_insert(reason);
}

/// Pass 1: fast lookup of all ignore files with the given names.
/// Exclude paths are skipped, but sentinel directories are walked in full
/// (a .tmignore may live inside). This is the only time we descend into
/// node_modules and the like — only in search of ignore files.
fn collect_ignore_files(
    roots: &[PathBuf],
    exclude_paths: &[PathBuf],
    names: &HashSet<String>,
    workers: usize,
) -> Vec<PathBuf> {
    let exclude_set: Arc<HashSet<PathBuf>> = Arc::new(exclude_paths.iter().cloned().collect());
    let names_set: Arc<HashSet<String>> = Arc::new(names.clone());
    let found: Arc<Mutex<Vec<PathBuf>>> = Arc::new(Mutex::new(Vec::new()));

    for root in roots {
        let walker = build_walker(root, workers).build_parallel();
        walker.run(|| {
            let exclude_set = exclude_set.clone();
            let names_set = names_set.clone();
            let found = found.clone();
            Box::new(move |res| {
                let entry = match res {
                    Ok(e) => e,
                    Err(_) => return WalkState::Continue,
                };
                let path = entry.path();

                if entry
                    .file_type()
                    .map(|t| t.is_dir())
                    .unwrap_or(false)
                    && exclude_set.contains(path)
                {
                    return WalkState::Skip;
                }

                if let Some(name) = path.file_name().and_then(|s| s.to_str())
                    && names_set.contains(name)
                    && entry.file_type().map(|t| t.is_file()).unwrap_or(false)
                {
                    found.lock().unwrap().push(path.to_path_buf());
                }
                WalkState::Continue
            })
        });
    }

    Arc::try_unwrap(found).unwrap().into_inner().unwrap()
}

fn build_walker(root: &Path, workers: usize) -> WalkBuilder {
    let mut b = WalkBuilder::new(root);
    b.hidden(false)
        .ignore(false)
        .git_ignore(false)
        .git_global(false)
        .git_exclude(false)
        .parents(false)
        .follow_links(false)
        .threads(workers);
    b
}

fn apply_exclusions(
    candidates: HashMap<PathBuf, Reason>,
    opts: &ScanOptions,
    workers: usize,
) -> Result<ScanReport> {
    use rayon::prelude::*;

    let mut report = ScanReport::default();

    // Stable output order.
    let mut sorted: Vec<(PathBuf, Reason)> = candidates.into_iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));

    // Drop child paths whose ancestor is also in the list — TM already
    // excludes descendants with the parent.
    let keep: Vec<(PathBuf, Reason)> = {
        let paths_only: Vec<PathBuf> = sorted.iter().map(|(p, _)| p.clone()).collect();
        sorted
            .into_iter()
            .filter(|(p, _)| !has_ancestor_in(&paths_only, p))
            .collect()
    };

    let mut state = if !opts.dry_run {
        State::load()?
    } else {
        State::default()
    };

    // Stage 1: size every candidate + check tmutil status in parallel.
    // `du -sk` and `tmutil isexcluded` are IO-bound; rayon dispatches them
    // across threads. Order is preserved by collecting from par_iter.
    // A local pool so the `workers` setting applies here too, not just
    // to the walk.
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .context("failed to build thread pool")?;
    let pb = make_work_spinner("checking candidates", keep.len());
    let mut prepared: Vec<Prepared> = pool.install(|| {
        keep.par_iter()
            .map(|(path, reason)| {
                let size = tmutil::dir_size_bytes(path);
                let already = tmutil::is_excluded(path).map_err(|e| e.to_string());
                pb.inc(1);
                Prepared {
                    path: path.clone(),
                    reason: reason.clone(),
                    size,
                    already,
                    apply_error: None,
                }
            })
            .collect()
    });
    pb.finish_and_clear();

    // Stage 2: apply exclusions (skip in dry_run). `tmutil::add_exclusion`
    // is a direct `setxattr` call — microseconds per path — so this runs
    // serially without a progress bar.
    if !opts.dry_run {
        for p in prepared.iter_mut() {
            if let Ok(false) = p.already
                && let Err(e) = tmutil::add_exclusion(&p.path)
            {
                p.apply_error = Some(e.to_string());
            }
        }
    }

    // Stage 3: print + update state in the original order.
    let action_new = if opts.dry_run {
        output::Action::WouldExclude
    } else {
        output::Action::Excluded
    };
    let mut total_bytes: u64 = 0;
    let mut total_already_bytes: u64 = 0;
    for p in prepared {
        let excluded_already = match &p.already {
            Ok(v) => *v,
            Err(e) => {
                report.failures.push((p.path.clone(), e.clone()));
                output::error(e);
                continue;
            }
        };
        let size_str = p.size.map(output::format_bytes);

        if excluded_already {
            report.already_excluded += 1;
            total_already_bytes += p.size.unwrap_or(0);
            if opts.verbose {
                output::exclusion_line(
                    &p.path,
                    &p.reason,
                    size_str.as_deref(),
                    output::Action::AlreadyExcluded,
                );
            }
            if !opts.dry_run && state.exclusions.contains_key(&p.path) {
                state.add(&p.path, p.reason.short());
            }
            continue;
        }

        if let Some(err) = &p.apply_error {
            report.failures.push((p.path.clone(), err.clone()));
            output::error(err);
            continue;
        }

        output::exclusion_line(&p.path, &p.reason, size_str.as_deref(), action_new);
        if !opts.dry_run {
            state.add(&p.path, p.reason.short());
        }
        total_bytes += p.size.unwrap_or(0);
        report.excluded.push((p.path, p.reason));
    }
    report.total_bytes = total_bytes;
    report.total_already_bytes = total_already_bytes;

    if !opts.dry_run {
        state.save()?;
    }

    Ok(report)
}

struct Prepared {
    path: PathBuf,
    reason: Reason,
    size: Option<u64>,
    already: Result<bool, String>,
    apply_error: Option<String>,
}

fn make_work_spinner(label: &'static str, total: usize) -> ProgressBar {
    let pb = ProgressBar::new(total as u64);
    pb.set_style(
        ProgressStyle::with_template(&format!(
            "  {{spinner:.cyan}} {label} {{pos}}/{{len}}"
        ))
        .unwrap()
        .tick_strings(&["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"]),
    );
    pb.enable_steady_tick(Duration::from_millis(80));
    pb
}

fn has_ancestor_in(all: &[PathBuf], path: &Path) -> bool {
    all.iter()
        .any(|other| other != path && path.starts_with(other))
}

fn make_spinner(msg: &str) -> ProgressBar {
    let pb = ProgressBar::new_spinner();
    pb.set_style(
        ProgressStyle::with_template("{spinner:.cyan} {msg}")
            .unwrap()
            .tick_strings(&["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"]),
    );
    pb.set_message(msg.to_string());
    pb.enable_steady_tick(Duration::from_millis(80));
    pb
}

fn make_counter_spinner(msg: &'static str, counter: Arc<AtomicU64>) -> ProgressBar {
    let pb = ProgressBar::new_spinner();
    pb.set_style(
        ProgressStyle::with_template("{spinner:.cyan} {msg}")
            .unwrap()
            .tick_strings(&["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"]),
    );
    pb.enable_steady_tick(Duration::from_millis(120));
    // Update message periodically from the counter.
    let pb_clone = pb.clone();
    std::thread::spawn(move || {
        while !pb_clone.is_finished() {
            let n = counter.load(Ordering::Relaxed);
            pb_clone.set_message(format!("{msg} ({n} dirs)"));
            std::thread::sleep(Duration::from_millis(150));
        }
    });
    pb
}
