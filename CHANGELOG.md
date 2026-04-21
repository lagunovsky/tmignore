# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - 2026-04-21

Initial release.

### Added

- `scan` — parallel walk of configured paths with sentinel-based detection of
  dependency directories (`node_modules`, `target`, `.venv`, `vendor`, …) and
  a built-in list of package-manager cache paths (`~/.npm`, `~/.cargo/registry`,
  `~/Library/Caches/*`, IDE extensions, …).
- `.tmignore` support (gitignore syntax, `!` whitelists), plus configurable
  external local ignore files (e.g. `.gitignore`, `.dockerignore`) and global
  ignore files.
- Rule priority: `.tmignore` > local external > global > sentinel > cache.
- Direct `setxattr` of `com.apple.metadata:com_apple_backup_excludeItem` —
  ~1000× faster than `tmutil addexclusion`, which goes through a ~10-second
  XPC round-trip to `backupd` per call.
- `list` — show exclusions recorded in `state.json`, with a live xattr check.
- `reset` — remove all Time Machine exclusions created by tmignore
  (supports `--dry-run`).
- `install` / `uninstall` — LaunchAgent (`com.tmignore.agent`) that runs
  `scan` on an interval (default 6 hours).
- TOML config at `~/.config/tmignore/config.toml`: custom `scan_paths`,
  `exclude_paths`, `known_patterns`, extra/disabled `cache_paths`, ignore-file
  names, worker count, service interval.
- CLI flags: `--dry-run`, `--verbose`, `--scan-path`, `--exclude-path`,
  `--local-ignore`, `--global-ignore`, `--config`, `--workers`.
- Aligned table output with per-path size (`du -sk`), coloured by reason.
- Summary totals for new and already-excluded bytes.

[Unreleased]: https://github.com/ivanlagunovsky/tmignore/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/ivanlagunovsky/tmignore/releases/tag/v0.1.0
