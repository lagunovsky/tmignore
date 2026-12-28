<p align="center">
  <img src="app/Sources/TMIgnore/Resources/AppIcon-master.png" width="80" height="80" alt="TMIgnore icon">
</p>

<h1 align="center">TMIgnore</h1>

<p align="center">Keep dependency folders and caches out of Time Machine.</p>

<p align="center">
  <a href="https://github.com/lagunovsky/tmignore/releases/latest"><img src="https://img.shields.io/github/v/release/lagunovsky/tmignore" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/macOS-13%2B-blue" alt="macOS 13+">
  <a href="LICENSE"><img src="https://img.shields.io/github/license/lagunovsky/tmignore" alt="MIT license"></a>
</p>

<img src="docs/images/panel.png" align="right" width="260" alt="TMIgnore menu bar panel">

TMIgnore is a menu bar app that keeps Time Machine from backing up what you can download or build again: `node_modules`, `target`, `.venv`, Gradle and Xcode build output, package-manager caches, toolchains.

On a developer's Mac these folders often outweigh everything else in the home folder, and they change all the time, so every hourly backup copies gigabytes that `npm install` or `cargo build` would recreate anyway. TMIgnore finds them and marks them excluded, the same way `tmutil addexclusion` does, and keeps doing it as new projects appear.

- **Only what's reproducible** — a `node_modules` is excluded only next to a `package.json`, a `target` only next to a `Cargo.toml`, so a folder that merely has the same name stays in the backup
- **Caches** — npm, Cargo, Go, pip, uv, Gradle, Maven, CocoaPods, rustup, Xcode DerivedData and more, plus any folder its tool tagged as a cache (`CACHEDIR.TAG`)
- **Your rules** — `.tmignore` files with `.gitignore` syntax, optionally your `.gitignore` files too, and extra folders in a config file
- **On its own** — new dependency folders are excluded within a couple of minutes, and a full scan runs every hour to every day
- **Fast** — the scanner is written in Rust and walks the home folder in parallel
- **Reversible** — every exclusion is recorded and can be listed or undone
- **Command line** — the same scanner as a `tmignore` command, for scripts and terminals

<br clear="right">

## Install

1. Install with [Homebrew](https://brew.sh), which also puts the `tmignore` command on your PATH:

   ```bash
   brew install --cask lagunovsky/apps/tmignore
   ```

   Or download the disk image from the [latest release](https://github.com/lagunovsky/tmignore/releases/latest), open it and drag TMIgnore to Applications.
2. Open it — the icon appears in the menu bar and the first scan starts.
3. Click the icon and choose **Allow Full Disk Access…**, then turn TMIgnore on in System Settings. Without it macOS asks separately for Desktop, Documents and other protected folders, or keeps the scan out of them.

Requires macOS 13 Ventura or later.

## Usage

| Action | Result |
|---|---|
| Click | Open the panel: last and next scan, what's excluded, settings |
| Click **Excluded** in the panel | List every folder TMIgnore has excluded; **+** adds your own, **−** takes it back |
| Right-click | Scan now |
| Option-click | Panel with **Show State File** |

A red dot on the icon means Full Disk Access is missing or the last scan failed.

To exclude by pattern rather than folder by folder, put a `.tmignore` file next to what it describes:

```gitignore
# ~/projects/renders/.tmignore
out/
*.mov
!final.mov
```

## Uninstall

TMIgnore's exclusions stay in place after the app is gone. To remove them first, run:

```bash
/Applications/TMIgnore.app/Contents/Helpers/tmignore reset
```

Then quit TMIgnore, move it to the Trash, and delete `~/.config/tmignore`. With Homebrew, `brew uninstall --zap --cask tmignore` does all three.

## Learn more

- [How it works](docs/how-it-works.md) — what gets excluded and why, rules, scheduling, Full Disk Access
- [Command line and configuration](docs/command-line.md) — the `tmignore` command, `config.toml`, `.tmignore`
- [Development](docs/development.md) — building, checks, releasing

## License

[MIT](LICENSE)
