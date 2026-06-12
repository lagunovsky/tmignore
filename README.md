# tmignore

Exclude development dependency directories and package-manager caches from
Time Machine backups on macOS. Faster, cheaper backups without losing any
recoverable data — everything `tmignore` excludes can be recreated by running
the corresponding install/build command.

## What it does

On each run `tmignore`:

1. Walks your home directory (or configured scan paths) in parallel.
2. Finds dependency directories (`node_modules`, `target`, `.venv`, `vendor`,
   …) but **only** when a matching sentinel file (`package.json`,
   `Cargo.toml`, `pyproject.toml`, …) is present next to them — so it won't
   touch a random directory happening to be named `target`.
3. Adds a fixed list of package-manager cache paths (`~/.npm`,
   `~/.cargo/registry`, `~/Library/Caches/pip`, IDE extensions, etc.) that
   are always safe to skip.
4. Honours `.tmignore` files anywhere in the tree (gitignore syntax, `!`
   for whitelisting), plus any external ignore files you configure.
5. Writes the Time Machine exclusion xattr on each match and records it in
   `state.json` so you can list or revert later.

Exclusions are set by writing the
`com.apple.metadata:com_apple_backup_excludeItem` xattr directly — the same
thing `tmutil addexclusion` does internally, but without the ~10-second
per-call backupd round-trip. Functionally identical; Time Machine picks it
up on the next backup pass.

## Install

```sh
# build and install to ~/.cargo/bin
cargo install --path .

# or build a release binary in-place
cargo build --release
# → target/release/tmignore
```

Requires Rust 1.88+ (edition 2024, let-chains).

## Usage

```sh
tmignore scan                     # scan and apply exclusions
tmignore scan --dry-run -v        # preview with sizes, don't change anything
tmignore scan --scan-path ~/code  # limit scan to one directory
tmignore list                     # show exclusions tmignore has made
tmignore reset                    # remove all tmignore exclusions
tmignore install                  # install as a LaunchAgent (every 6h)
tmignore uninstall                # remove the LaunchAgent
```

Common flags:

- `--dry-run` — show what would be excluded; don't write any exclusions or state
- `-v / --verbose` — include `already excluded` rows and diagnostics
- `--scan-path PATH` — override scan roots (repeatable)
- `--exclude-path PATH` — skip these paths (repeatable)
- `--local-ignore NAME` — honour local files with this name as
  gitignore-style rules (e.g. `--local-ignore .gitignore`, repeatable)
- `--global-ignore PATH` — additional global ignore files (repeatable)
- `--config PATH` — override config file location
- `--workers N` — thread count for the walk (default: num_cpus)

## Config

Optional, at `~/.config/tmignore/config.toml`:

```toml
# Where to scan (default: $HOME)
scan_paths = ["~"]

# Directories skipped during walk (defaults include .Trash, Library,
# Applications, Downloads, Music, Pictures)
exclude_paths = ["~/archive"]

# Extra sentinel rules, on top of the built-in list
[[known_patterns]]
directory = "build"
sentinel  = "CMakeLists.txt"

# Extra cache paths (excluded unconditionally)
cache_paths = ["~/work/big-shared-cache"]

# Disable specific paths from the built-in cache list
disabled_cache_paths = ["~/.cocoapods/repos"]

# Local ignore filenames to read during scan (gitignore syntax)
local_ignore_files = [".gitignore", ".dockerignore"]

# Global ignore files (gitignore syntax)
global_ignore_files = ["~/.config/git/ignore"]

# Walker threads (0 = auto)
workers = 0

# Service interval for `install` (default 21600 = 6 hours)
service_interval_seconds = 21600
```

## .tmignore

Drop a `.tmignore` file anywhere in the scanned tree. Syntax is the same as
`.gitignore`. Patterns mean *exclude from Time Machine*; `!` patterns mean
*don't exclude, even if another rule says to*.

```
# ~/projects/.tmignore
big_generated_dir/
dataset-cache/

# but keep this one
!dataset-cache/important/
```

## Rule priority

When multiple rules apply to the same path:

1. **`.tmignore`** — highest priority. A `!` whitelist here overrides
   everything else.
2. **External local ignore files** (`--local-ignore`).
3. **Global ignore files** (`--global-ignore` / config).
4. **Sentinel pairs** (built-in + config).
5. **Cache paths** — unconditional; applied separately from the walk.

## Output

```
  [cache]               would exclude        521.1 MB  /Users/me/.antigravity/extensions
  [cache]               would exclude         34.5 MB  /Users/me/.bun/install/cache
  [package.json]        would exclude          7.1 MB  /Users/me/code/proj/node_modules
  [.tmignore]           would exclude          200 MB  /Users/me/work/dataset-cache
  [cache]               already excluded     165.7 MB  /Users/me/Library/Caches/go-build

→ dry-run: would exclude 16 (3.07 GB), already excluded 6 (995.2 MB)
```

## Files

- `~/.config/tmignore/config.toml` — config (optional)
- `~/.config/tmignore/state.json` — record of exclusions `tmignore` made;
  used by `list` and `reset`
- `~/Library/LaunchAgents/com.tmignore.agent.plist` — created by `install`

## License

MIT
