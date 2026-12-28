# Command line and configuration

## The `tmignore` command

The scanner the app runs is a command-line tool, and works on its own too. The app carries it; to call it by name, link it into a folder on your `PATH`:

```bash
ln -s /Applications/TMIgnore.app/Contents/Helpers/tmignore ~/.local/bin/tmignore
```

Or build it from source with `cargo install --path .` (into `~/.cargo/bin`).

| Command | What it does |
|---|---|
| `tmignore scan` | Scan and exclude what's found |
| `tmignore scan --dry-run -v` | Show what would be excluded, with sizes; change nothing |
| `tmignore scan --scan-path ~/code` | Scan only this folder (repeatable); only caches inside it are touched |
| `tmignore check FOLDER…` | Check only these folders and the ones directly in them, by the same rules |
| `tmignore add FOLDER…` | Exclude folders of your choice, now and on every scan |
| `tmignore remove FOLDER…` | Put folders you added back into backups |
| `tmignore list` | Every exclusion TMIgnore has made, and whether it's still in place |
| `tmignore reset` | Remove them all (`--dry-run` to preview) |
| `tmignore status` | The last scan, the number of exclusions, file locations |
| `tmignore config set KEY JSON` | Change `config.toml` in place, keeping its comments |
| `tmignore config show` | The effective config, defaults included |
| `tmignore install` / `uninstall` | A LaunchAgent that scans every 6 hours, for Macs without the app |

Options for `scan`:

| Option | Meaning |
|---|---|
| `--dry-run` | Don't write exclusions or state |
| `-v`, `--verbose` | Also list folders that were already excluded, and diagnostics |
| `--scan-path PATH` | Scan these folders instead of the configured ones (repeatable) |
| `--exclude-path PATH` | Skip these folders (repeatable) |
| `--local-ignore NAME` | Also read files with this name as ignore rules, e.g. `.gitignore` (repeatable) |
| `--global-ignore PATH` | An extra global ignore file (repeatable) |
| `--workers N` | Threads for the walk (default: one per core) |

Global options: `--config PATH` for another config file, `--json` for machine-readable output (`scan` prints NDJSON progress events and a result, `check`, `list` and `status` print one document).

A scan or check that finds a scan running exits with code 75.

`check` without folders reads paths separated by NUL from standard input.

```
  [cache]               would exclude        521.1 MB  /Users/me/.antigravity/extensions
  [package.json]        would exclude          7.1 MB  /Users/me/code/proj/node_modules
  [CACHEDIR.TAG]        would exclude        173.3 MB  /Users/me/code/tool/.venv
  [.tmignore]           would exclude          200 MB  /Users/me/work/dataset-cache
  [cache]               already excluded     165.7 MB  /Users/me/Library/Caches/go-build

→ dry-run: would exclude 4 (902.1 MB), already excluded 1 (165.7 MB)
```

Don't run `tmignore install` from a build folder such as `target/release`: the LaunchAgent points at the binary that installed it, and once a `cargo clean` or a disk cleaner removes the folder, the agent stops and cleanup tools delete it as broken. `install` refuses to run from there.

## config.toml

Optional, at `~/.config/tmignore/config.toml` (or `$XDG_CONFIG_HOME/tmignore`). **Edit Config…** in the panel opens it, creating a commented template first. Changes apply from the next scan.

```toml
# Where to scan (default: your home folder)
scan_paths = ["~"]

# Folders the walk skips, on top of .Trash, Library, Applications,
# Downloads, Music and Pictures
exclude_paths = ["~/archive"]

# Extra folders to exclude wherever they are. `*`, `?`, `[…]` and `{a,b}`
# match folder names, for folders that change with versions. `tmignore add`
# and + in the Excluded Folders window write here
cache_paths = [
  "~/models",
  "~/Library/Application Support/JetBrains/*/plugins",
  "~/work/renders/*/out",
]

# Built-in caches to leave in the backup
disabled_cache_paths = ["~/.cocoapods/repos"]

# Files read as ignore rules wherever they are (gitignore syntax);
# the panel's .gitignore checkbox adds ".gitignore" here
local_ignore_files = [".gitignore", ".dockerignore"]

# Ignore files whose patterns apply to everything scanned; a pattern
# starting with / is an absolute path
global_ignore_files = ["~/.config/git/ignore"]

# Walker threads (0 = one per core)
workers = 0

# Scan interval in seconds (default 21600 = 6 hours); the panel sets it
service_interval_seconds = 21600

# Extra dependency folders: `directory` is excluded next to `sentinel`.
# Tables go last: in TOML every key after `[[known_patterns]]` belongs to it.
[[known_patterns]]
directory = "build"
sentinel  = "CMakeLists.txt"
```

Unknown keys are an error, so a typo, or a key a table swallowed, doesn't go unnoticed.

## .tmignore

A `.tmignore` file anywhere in the scanned folders, in `.gitignore` syntax. Patterns are relative to the file's folder. A pattern means *exclude*; a `!` pattern means *keep in the backup*, whatever other rules say.

```gitignore
# ~/projects/.tmignore
big_generated_dir/
dataset-cache/

# but keep this one
!dataset-cache/important/
```

## Files

| Path | Contents |
|---|---|
| `~/.config/tmignore/config.toml` | Configuration (optional) |
| `~/.config/tmignore/state.json` | Exclusions TMIgnore made and the last scan's summary |
| `~/.config/tmignore/scan.lock` | Held while a scan or check runs |
| `~/.config/tmignore/state.lock` | Held while `state.json` is being changed |
| `~/Library/LaunchAgents/com.tmignore.agent.plist` | Created by `tmignore install` |
