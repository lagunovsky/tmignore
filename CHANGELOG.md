# Changelog

## 0.2.0 — 2026-12-09

- Added: TMIgnore, a menu bar app around the scanner. It scans on a schedule from every hour to every day, shows the last scan and how much is excluded, lists the excluded folders, checks Full Disk Access, and updates itself. On first launch it replaces the LaunchAgent from `tmignore install`
- Added: scheduled scans run at low priority on two threads, so they stay out of the way; a scan you start yourself uses every core, and starting one during a scheduled scan restarts it at full speed
- Added: folders that their tool marked with a `CACHEDIR.TAG` (Cargo, Gradle, uv, pytest and others) are excluded
- Added: more build folders: `.angular`, `.cxx`, `.kotlin`, `.next`, `.nuxt`, `.svelte-kit`, `.turbo`, `.zig-cache`, `zig-out`, and `.gradle` next to a Gradle settings file
- Added: more caches: `~/.cache`, rustup toolchains, Gradle's daemon, native libraries and wrapper distributions, Node versions from fnm and nvm, Xcode DerivedData and iOS DeviceSupport, Docker Scout
- Added: `cache_paths` in the config accept wildcards such as `~/Library/Application Support/JetBrains/*/plugins`, for folders whose names change with versions
- Added: `tmignore status`, `tmignore config set` (edits `config.toml` in place, keeping comments), `tmignore config show`, and `--json` output
- Fixed: a LaunchAgent installed from a build folder stopped without a word once the folder was cleaned, and cleanup tools then deleted it as broken. `tmignore install` now refuses to run from a build folder
- Fixed: a Go module cache outside `~/go` failed to exclude on every scan; it is now excluded as a whole
- Fixed: `scan --scan-path` also excluded the built-in caches outside the given folder
- Fixed: a relative `--scan-path` recorded relative paths, which `list` and `reset` couldn't find later
- Fixed: two scans running at once could overwrite each other's records; the second one now stops
- Fixed: the config example put `[[known_patterns]]` before other keys, which TOML then reads as part of that table and drops. The example is fixed, and an unknown key in the config is now an error
- Fixed: an exclusion that failed didn't say why
- Fixed: config and state now live in `~/.config/tmignore` as documented, not in `~/Library/Application Support/tmignore`; an existing folder moves on its own
- Fixed: every scan rewrote the date each exclusion was added
- Fixed: `reset` dropped the record of an exclusion it couldn't check
- Fixed: global ignore files didn't apply to scan folders outside the home folder

## 0.1.0 — 2026-04-21

First release: the `tmignore` command-line tool.
