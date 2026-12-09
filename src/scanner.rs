use anyhow::{Context, Result};
use ignore::{WalkBuilder, WalkState};
use indicatif::{ProgressBar, ProgressDrawTarget, ProgressStyle};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::config::Config;
use crate::ignore_layers::{
    IgnoreHierarchy, IgnoreLayer, MatchResult, load_global_ignore_file, load_local_ignore_file,
};
use crate::output::{self, Reason};
use crate::sentinels;
use crate::state::{LastScan, State};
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
    pub excluded: Vec<(PathBuf, Reason, Option<u64>)>,
    pub already_excluded: usize,
    pub failures: Vec<(PathBuf, String)>,
    pub total_bytes: u64,
    pub total_already_bytes: u64,
    pub visited: u64,
    pub duration: Duration,
}

/// Progress shared with the JSON reporter thread.
struct Progress {
    phase: AtomicU8,
    /// Directories visited by the main walk.
    visited: Arc<AtomicU64>,
    /// Candidates sized and checked so far, out of `check_total`.
    checked: AtomicU64,
    check_total: AtomicU64,
}

const PHASE_INDEX: u8 = 0;
const PHASE_SCAN: u8 = 1;
const PHASE_CHECK: u8 = 2;
const PHASE_FINISHED: u8 = 3;

impl Progress {
    fn new() -> Self {
        Progress {
            phase: AtomicU8::new(PHASE_INDEX),
            visited: Arc::new(AtomicU64::new(0)),
            checked: AtomicU64::new(0),
            check_total: AtomicU64::new(0),
        }
    }

    fn set_phase(&self, phase: u8) {
        self.phase.store(phase, Ordering::Relaxed);
    }
}

fn spawn_json_progress(progress: Arc<Progress>) -> Option<std::thread::JoinHandle<()>> {
    if !output::is_json() {
        return None;
    }
    Some(std::thread::spawn(move || {
        loop {
            let phase = progress.phase.load(Ordering::Relaxed);
            if phase == PHASE_FINISHED {
                break;
            }
            let (name, done, total) = match phase {
                PHASE_INDEX => ("index", 0, 0),
                PHASE_SCAN => ("scan", progress.visited.load(Ordering::Relaxed), 0),
                _ => (
                    "check",
                    progress.checked.load(Ordering::Relaxed),
                    progress.check_total.load(Ordering::Relaxed),
                ),
            };
            output::json_line(&serde_json::json!({
                "event": "progress",
                "phase": name,
                "done": done,
                "total": total,
            }));
            std::thread::sleep(Duration::from_millis(500));
        }
    }))
}

/// Main entry point of the scanner. In `dry_run` mode tmutil is not called
/// and state.json is not written.
pub fn run_scan(config: &Config, opts: &ScanOptions) -> Result<ScanReport> {
    let started = Instant::now();
    let progress = Arc::new(Progress::new());
    let reporter = spawn_json_progress(progress.clone());
    let result = run_scan_inner(config, opts, &progress, started);
    progress.set_phase(PHASE_FINISHED);
    if let Some(handle) = reporter {
        let _ = handle.join();
    }
    result
}

fn run_scan_inner(
    config: &Config,
    opts: &ScanOptions,
    progress: &Arc<Progress>,
    started: Instant,
) -> Result<ScanReport> {
    // Merge CLI overrides on top of config.
    // CLI paths may be relative; walk results become state.json keys and
    // are compared against exclude/cache paths, so make them absolute.
    let scan_paths = if opts.cli_scan_paths.is_empty() {
        config.scan_paths.clone()
    } else {
        absolutize(&opts.cli_scan_paths)?
    };
    let mut exclude_paths = config.exclude_paths.clone();
    exclude_paths.extend(absolutize(&opts.cli_exclude_paths)?);
    // Cache paths don't need to be walked — they are processed separately.
    let cache_paths: Vec<PathBuf> = config
        .cache_paths
        .iter()
        .flat_map(|p| crate::paths::expand_glob(p))
        .collect();
    exclude_paths.extend(cache_paths.iter().cloned());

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

    let hierarchy = Arc::new(build_hierarchy(
        &scan_paths,
        &exclude_paths,
        &local_ignore_names,
        &global_ignore_files,
        workers,
        opts.verbose,
    ));

    // Pass 2: main scan.
    let sentinel_map = Arc::new(sentinels::build_sentinel_map(&config.extra_sentinels));
    let exclude_set = Arc::new(exclude_paths.iter().cloned().collect::<HashSet<_>>());
    let candidates: Arc<Mutex<HashMap<PathBuf, Reason>>> = Arc::new(Mutex::new(HashMap::new()));
    let visited = progress.visited.clone();
    progress.set_phase(PHASE_SCAN);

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
        let mut cands = lock(&candidates);
        for cache in &cache_paths {
            if !cache.exists() {
                continue;
            }
            // An explicit --scan-path narrows the run to those roots — don't
            // touch caches elsewhere in $HOME behind the user's back.
            if !opts.cli_scan_paths.is_empty()
                && !scan_paths.iter().any(|root| cache.starts_with(root))
            {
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

    let candidates: HashMap<PathBuf, Reason> = std::mem::take(&mut *lock(&candidates));

    output::info(format!(
        "visited {} dirs; {} candidates found",
        visited.load(Ordering::Relaxed),
        candidates.len()
    ));

    let visited = visited.load(Ordering::Relaxed);
    apply_exclusions(candidates, opts, workers, progress, visited, started)
}

fn absolutize(paths: &[PathBuf]) -> Result<Vec<PathBuf>> {
    paths
        .iter()
        .map(|p| std::path::absolute(p).with_context(|| format!("invalid path: {}", p.display())))
        .collect()
}

/// Loads global ignore files, then walks the scan roots once to find local
/// ones (`.tmignore` and the configured names) and builds their layers.
fn build_hierarchy(
    scan_paths: &[PathBuf],
    exclude_paths: &[PathBuf],
    local_ignore_names: &[String],
    global_ignore_files: &[PathBuf],
    workers: usize,
    verbose: bool,
) -> IgnoreHierarchy {
    // Global ignore files — load upfront.
    let mut global_layers: Vec<IgnoreLayer> = Vec::new();
    for gi_path in global_ignore_files {
        match load_global_ignore_file(gi_path) {
            Ok(Some(layer)) => global_layers.push(layer),
            Ok(None) => output::dim(format!("global ignore not found: {}", gi_path.display())),
            Err(e) => output::warn(format!("{e:#}")),
        }
    }

    // Pass 1: collect local ignore files (.tmignore + local_ignore_names).
    let mut search_names: HashSet<String> = local_ignore_names.iter().cloned().collect();
    search_names.insert(".tmignore".to_string());

    let pb_index = make_spinner("Indexing ignore files");
    let ignore_files = collect_ignore_files(scan_paths, exclude_paths, &search_names, workers);
    pb_index.finish_and_clear();

    if verbose {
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
            Err(e) => output::warn(format!("{e:#}")),
        }
    }
    // Deterministic order — stable output and predictable overrides.
    tmignore_layers.sort_by(|a, b| a.root.cmp(&b.root));
    local_external_layers.sort_by(|a, b| a.root.cmp(&b.root));

    IgnoreHierarchy {
        global: global_layers,
        local_external: local_external_layers,
        tmignore: tmignore_layers,
    }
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
            let is_dir = entry.file_type().is_some_and(|t| t.is_dir());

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

            // A Go module cache under any GOPATH, not just ~/go: excluded
            // whole. Go makes it read-only, so its vendor/ dirs can't take
            // the xattr themselves.
            if is_go_module_cache(path) {
                insert_candidate(&candidates, path.to_path_buf(), Reason::Cache);
                return WalkState::Skip;
            }

            if has_cachedir_tag(path) {
                insert_candidate(&candidates, path.to_path_buf(), Reason::CacheTag);
                return WalkState::Skip;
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

            // Time Machine skips everything under an excluded directory, so
            // there's nothing to gain by descending into one (cargo's own
            // `target`, a manually excluded folder, a read-only Go module
            // cache with `vendor/` dirs we couldn't write to anyway).
            if matches!(tmutil::is_excluded(path), Ok(true)) {
                return WalkState::Skip;
            }

            WalkState::Continue
        })
    });
}

/// `$GOPATH/pkg/mod`, recognised by the `cache/download` Go keeps inside it.
fn is_go_module_cache(path: &Path) -> bool {
    path.file_name().is_some_and(|n| n == "mod")
        && path
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|n| n == "pkg")
        && path.join("cache").join("download").is_dir()
}

/// The first bytes of a valid `CACHEDIR.TAG` (<https://bford.info/cachedir/>).
const CACHEDIR_TAG_SIGNATURE: &[u8] = b"Signature: 8a477f597d28d172789f06886806bc55";

/// A directory its owner marked as a cache. The signature check keeps a
/// stray file with that name from excluding anything.
fn has_cachedir_tag(path: &Path) -> bool {
    use std::io::Read;
    let Ok(file) = std::fs::File::open(path.join("CACHEDIR.TAG")) else {
        return false;
    };
    let mut head = [0u8; CACHEDIR_TAG_SIGNATURE.len()];
    file.take(head.len() as u64).read_exact(&mut head).is_ok() && head == CACHEDIR_TAG_SIGNATURE
}

/// A walker thread that panicked leaves the data it guarded intact.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn insert_candidate(
    candidates: &Arc<Mutex<HashMap<PathBuf, Reason>>>,
    path: PathBuf,
    reason: Reason,
) {
    let mut guard = lock(candidates);
    guard.entry(path).or_insert(reason);
}

/// Pass 1: fast lookup of all ignore files with the given names.
/// Exclude paths are skipped, but sentinel directories are walked in full
/// (a .tmignore may live inside). This is the only time we descend into
/// `node_modules` and the like — only in search of ignore files.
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
                let Ok(entry) = res else {
                    return WalkState::Continue;
                };
                let path = entry.path();

                if entry.file_type().is_some_and(|t| t.is_dir()) && exclude_set.contains(path) {
                    return WalkState::Skip;
                }

                if let Some(name) = path.file_name().and_then(|s| s.to_str())
                    && names_set.contains(name)
                    && entry.file_type().is_some_and(|t| t.is_file())
                {
                    lock(&found).push(path.to_path_buf());
                }
                WalkState::Continue
            })
        });
    }

    std::mem::take(&mut *lock(&found))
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
    progress: &Progress,
    visited: u64,
    started: Instant,
) -> Result<ScanReport> {
    let mut report = ScanReport::default();

    // Stable output order.
    let mut sorted: Vec<(PathBuf, Reason)> = candidates.into_iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));

    let mut prepared = prepare_candidates(sorted, workers, progress)?;
    let mut state = if opts.dry_run {
        State::default()
    } else {
        State::load()?
    };

    // Stage 2: apply exclusions (skip in dry_run). `tmutil::add_exclusion`
    // is a direct `setxattr` call — microseconds per path — so this runs
    // serially without a progress bar.
    if !opts.dry_run {
        for p in &mut prepared {
            if let Ok(false) = p.already
                && let Err(e) = tmutil::add_exclusion(&p.path)
            {
                p.apply_error = Some(format!("{e:#}"));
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
        report.excluded.push((p.path, p.reason, p.size));
    }
    report.total_bytes = total_bytes;
    report.total_already_bytes = total_already_bytes;
    report.visited = visited;
    report.duration = started.elapsed();

    if !opts.dry_run {
        state.last_scan = Some(LastScan {
            finished_at: chrono::Utc::now(),
            duration_secs: report.duration.as_secs_f64(),
            visited_dirs: visited,
            excluded_new: report.excluded.len(),
            bytes_new: total_bytes,
            already_excluded: report.already_excluded,
            bytes_already: total_already_bytes,
            failures: report.failures.len(),
        });
        state.save()?;
    }

    Ok(report)
}

/// Stage 1: drop candidates inside other candidates, then size each one and
/// check its current status. `du -sk` and the xattr read are IO-bound, so
/// they run in parallel; collecting from `par_iter` keeps the order.
fn prepare_candidates(
    sorted: Vec<(PathBuf, Reason)>,
    workers: usize,
    progress: &Progress,
) -> Result<Vec<Prepared>> {
    use rayon::prelude::*;

    // Drop child paths whose ancestor is also in the list — TM already
    // excludes descendants with the parent.
    let keep: Vec<(PathBuf, Reason)> = {
        let paths_only: Vec<PathBuf> = sorted.iter().map(|(p, _)| p.clone()).collect();
        sorted
            .into_iter()
            .filter(|(p, _)| !has_ancestor_in(&paths_only, p))
            .collect()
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
    progress
        .check_total
        .store(keep.len() as u64, Ordering::Relaxed);
    progress.set_phase(PHASE_CHECK);
    let prepared: Vec<Prepared> = pool.install(|| {
        keep.par_iter()
            .map(|(path, reason)| {
                let size = tmutil::dir_size_bytes(path);
                let already = tmutil::is_excluded(path).map_err(|e| format!("{e:#}"));
                pb.inc(1);
                progress.checked.fetch_add(1, Ordering::Relaxed);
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
    Ok(prepared)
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
    pb.set_style(spinner_style(&format!(
        "  {{spinner:.cyan}} {label} {{pos}}/{{len}}"
    )));
    pb.enable_steady_tick(Duration::from_millis(80));
    hide_in_json(pb)
}

fn spinner_style(template: &str) -> ProgressStyle {
    ProgressStyle::with_template(template)
        .unwrap_or_else(|_| ProgressStyle::default_spinner())
        .tick_strings(&["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"])
}

fn has_ancestor_in(all: &[PathBuf], path: &Path) -> bool {
    all.iter()
        .any(|other| other != path && path.starts_with(other))
}

fn make_spinner(msg: &str) -> ProgressBar {
    let pb = ProgressBar::new_spinner();
    pb.set_style(spinner_style("{spinner:.cyan} {msg}"));
    pb.set_message(msg.to_string());
    pb.enable_steady_tick(Duration::from_millis(80));
    hide_in_json(pb)
}

fn make_counter_spinner(msg: &'static str, counter: Arc<AtomicU64>) -> ProgressBar {
    let pb = ProgressBar::new_spinner();
    pb.set_style(spinner_style("{spinner:.cyan} {msg}"));
    pb.enable_steady_tick(Duration::from_millis(120));
    let pb = hide_in_json(pb);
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

/// Spinners would interleave with NDJSON if stderr happened to be a terminal.
fn hide_in_json(pb: ProgressBar) -> ProgressBar {
    if output::is_json() {
        pb.set_draw_target(ProgressDrawTarget::hidden());
    }
    pb
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tmignore-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn cachedir_tag_needs_the_signature() {
        let dir = temp_dir("cachedir");
        assert!(!has_cachedir_tag(&dir));
        std::fs::write(dir.join("CACHEDIR.TAG"), "not a tag").unwrap();
        assert!(!has_cachedir_tag(&dir));
        std::fs::write(
            dir.join("CACHEDIR.TAG"),
            "Signature: 8a477f597d28d172789f06886806bc55\n# a cache\n",
        )
        .unwrap();
        assert!(has_cachedir_tag(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn go_module_cache_is_recognised_by_its_layout() {
        let root = temp_dir("gomod");
        let modcache = root.join("pkg").join("mod");
        std::fs::create_dir_all(&modcache).unwrap();
        assert!(!is_go_module_cache(&modcache));
        std::fs::create_dir_all(modcache.join("cache").join("download")).unwrap();
        assert!(is_go_module_cache(&modcache));
        assert!(!is_go_module_cache(&root));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn nested_candidates_are_dropped() {
        let all = vec![
            PathBuf::from("/a/node_modules"),
            PathBuf::from("/a/node_modules/x/node_modules"),
        ];
        assert!(!has_ancestor_in(&all, Path::new("/a/node_modules")));
        assert!(has_ancestor_in(
            &all,
            Path::new("/a/node_modules/x/node_modules")
        ));
        // A sibling that only shares a name prefix is not a descendant
        assert!(!has_ancestor_in(&all, Path::new("/a/node_modules2")));
    }
}
