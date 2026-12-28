# How TMIgnore works

The menu bar app schedules scans and shows their results. The scanning itself is done by `tmignore`, a command-line tool written in Rust that ships inside the app (`Contents/Helpers/tmignore`); the app runs it and reads its JSON output.

## What gets excluded

### Dependency and build folders

A folder is excluded when its name and a file next to it say it was made by a tool. `node_modules` alone proves nothing, a folder by that name might be yours; `node_modules` beside a `package.json` is what `npm install` builds.

| Folder | Excluded when next to |
|---|---|
| `.angular` | `angular.json` |
| `.build` | `Package.swift`, `mix.exs` |
| `.cxx` | `build.gradle`, `build.gradle.kts` |
| `.dart_tool`, `.packages` | `pubspec.yaml` |
| `.gradle` | `build.gradle`, `build.gradle.kts`, `settings.gradle`, `settings.gradle.kts` |
| `.kotlin` | `build.gradle.kts`, `settings.gradle.kts` |
| `.next`, `.nuxt`, `.parcel-cache`, `.svelte-kit`, `.turbo` | `package.json` |
| `.nox` | `noxfile.py` |
| `.stack-work` | `stack.yaml` |
| `.terraform.d` | `.terraformrc` |
| `.terragrunt-cache` | `terragrunt.hcl` |
| `.tox` | `tox.ini` |
| `.vagrant` | `Vagrantfile` |
| `.venv` | `requirements.txt`, `pyproject.toml` |
| `.zig-cache`, `zig-out` | `build.zig` |
| `Carthage` | `Cartfile` |
| `Pods` | `Podfile` |
| `bower_components` | `bower.json` |
| `build` | `build.gradle`, `build.gradle.kts`, `pubspec.yaml`, `setup.py` |
| `cdk.out` | `cdk.json` |
| `deps` | `mix.exs` |
| `dist` | `setup.py` |
| `node_modules` | `package.json` |
| `target` | `Cargo.toml`, `pom.xml`, `build.sbt`, `plugins.sbt` |
| `vendor` | `composer.json`, `Gemfile`, `go.mod` |
| `venv` | `requirements.txt` |

The config file adds pairs of your own (`known_patterns`).

### Caches

Folders that hold only downloads and builds, excluded wherever they are:

- **General** — `~/.cache`, which by definition holds only what can be deleted
- **JavaScript** — npm, Yarn, pnpm, Bun, Corepack, Deno, Puppeteer, Playwright; Node versions installed by fnm and nvm
- **Rust** — Cargo's registry and git checkouts, rustup toolchains
- **Go** — the module cache and the build cache. A module cache under any `GOPATH` is recognised by its layout (`pkg/mod` with `cache/download` inside), not only `~/go/pkg/mod`
- **Python** — pip, Poetry, uv
- **JVM** — Gradle's caches, daemon, native libraries and wrapper distributions; Maven, Ivy, sbt
- **Apple** — Xcode DerivedData and iOS DeviceSupport, CocoaPods
- **Embedded** — PlatformIO's toolchains, frameworks and downloads; ESP-IDF and its tools in `~/.espressif`
- **Others** — Composer, NuGet, pub, Stack, Cabal, Mix, Hex, Hugging Face, Docker Scout, the extensions of VS Code and its forks

The full list is `BUILTIN_CACHE_PATHS` in [`src/sentinels.rs`](../src/sentinels.rs). The config file adds folders (`cache_paths`, with wildcards for names that change with versions) and turns built-in ones off (`disabled_cache_paths`).

A folder that holds a `CACHEDIR.TAG` file with the standard signature ([Cache Directory Tagging Specification](https://bford.info/cachedir/)) is excluded too. Cargo, Gradle, uv, pytest and others mark their caches that way, so caches no list knows about are covered.

### Your rules

- **Folders you add** with **+** in the Excluded Folders window (or `tmignore add`) are excluded at once and kept in `cache_paths` in the config, so a scan excludes them again if they are recreated. **−** puts them back into backups. Folders found by a rule can't be removed there, since the next scan would exclude them again: keep those with a `!` pattern. System folders such as `/private` can't be added, but their temporary contents (`/private/tmp`, `/private/var/tmp`, your `$TMPDIR`) are left out of backups by macOS itself.
- **`.tmignore`** files anywhere in the scanned folders, in `.gitignore` syntax: a pattern excludes, a `!` pattern keeps something in the backup whatever other rules say.
- **`.gitignore`** files, when **Exclude what .gitignore ignores** is on. Whatever git ignores is usually generated, but not always: check that nothing you care about lives only in an ignored folder on this Mac.
- **Global ignore files** from the config, with patterns that can name absolute paths.

When rules disagree, the more specific one wins:

1. `.tmignore` — a `!` here overrides everything else
2. `.gitignore` and other local ignore files
3. Global ignore files
4. Dependency folders
5. Caches

## Where it looks

The scan walks your home folder, skipping `Library`, `Applications`, `Downloads`, `Music`, `Pictures` and the Trash: dependency folders don't live there, and skipping them makes the walk much faster. The caches listed above are checked by path wherever they are, including in `Library`.

It doesn't descend into a folder that is already excluded (by TMIgnore, by Cargo, which excludes its own `target`, or by you): Time Machine skips everything inside it anyway.

## How a folder is excluded

TMIgnore writes the extended attribute `com.apple.metadata:com_apple_backup_excludeItem` on the folder, the same value `tmutil addexclusion` writes. Time Machine reads it during the next backup and skips the folder with everything in it. Writing the attribute directly takes microseconds; `tmutil` goes through `backupd` and takes about ten seconds per folder.

The exclusion belongs to the folder, not its path. Delete a `node_modules` and install again, and the new folder is backed up until TMIgnore excludes it again, a minute or two later.

macOS protects app bundles: nothing without App Management permission may change them, extended attributes included. To keep apps out of backups, exclude the folder that holds them (`~/Applications`) instead of each `.app`.

Every exclusion TMIgnore makes is recorded in `~/.config/tmignore/state.json`. **Excluded** in the panel lists them, with folders that no longer exist or lost their exclusion marked. A scan drops the records of deleted folders, except those you added yourself and those on a disk that isn't connected; `tmignore reset` removes them all. Folders that were already excluded before TMIgnore found them aren't recorded, so `reset` leaves them as they were.

## Scheduling

A scan runs when the interval chosen in the panel (stored as `service_interval_seconds` in `config.toml`) has passed since the last finished scan. The app checks once a minute and after the Mac wakes. Scans started on a schedule stay out of the way: they run at utility priority, which macOS puts behind anything interactive and whose disk reads it throttles, on two threads, so a scan takes at most about two cores. A scan you start yourself, with a right-click or the button in the panel, runs at full priority on every core. Start one while a scheduled scan runs (the button shows a hare then) and the scheduled one stops and a full speed scan takes its place; folders already excluded stay excluded.

The last scan is recorded in `state.json`, so a scan run from the terminal counts too. Scans take a lock (`~/.config/tmignore/scan.lock`), so two never run at once: a scan that finds one already running stops, and the app tries again ten minutes later.

### Between scans

macOS keeps a journal of folders whose contents changed; Time Machine and Spotlight use it. Once a minute the app reads what is new there and passes those folders to `tmignore check`, which applies the rules of a scan to each of them, to the folders directly inside and to the folders that hold it. A `node_modules` that has just been installed is excluded a minute or two later, without walking the home folder. The app remembers where it stopped, so changes made while it wasn't running are checked too.

A scan is still needed for what the journal doesn't show: rules changed in `.tmignore`, `.gitignore` or the config that apply to old folders, and a project moved in whole from a place that isn't scanned. If macOS reports that it lost track of changes, or more than 50,000 folders changed at once, the app scans early, at most once an hour.

Older setups ran `tmignore install`, a LaunchAgent that scanned on its own schedule. The app removes it on first launch and takes over.

## Full Disk Access

macOS guards Desktop, Documents, iCloud Drive and some other folders: an app reading them gets a prompt for each, and a background scan has no one to answer it. Full Disk Access lifts that. There is no prompt for it either: you turn it on in System Settings → Privacy & Security → Full Disk Access.

The scanner runs as a child of the app, so the app's permission covers it. TMIgnore checks whether it has access by trying to read the system's privacy database, which only Full Disk Access allows, and shows the result in the panel.

## Updates

TMIgnore updates itself with [Sparkle](https://sparkle-project.org). Once a day it reads `appcast.xml` from the latest GitHub release; when that lists a newer build, it offers to download the disk image, checks its EdDSA signature against the public key built into the app, and replaces itself. **Check for Updates…** in the panel checks right away.

## Privacy

Scans happen on your Mac and their results stay in `~/.config/tmignore`. The only network request TMIgnore makes is the daily update check.
