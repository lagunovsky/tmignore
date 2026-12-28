# Development

The scanner is a Rust CLI (`src/`). The menu bar app (`app/`) is a Swift package that bundles the CLI and runs it: all scanning and exclusion logic stays in Rust.

You need macOS 13 or later, rustup (the toolchain is pinned in `rust-toolchain.toml`) and Xcode 15 or later (Swift 5.9).

## Building

```bash
cargo build --release        # the CLI alone → target/release/tmignore
./build.sh                   # the app with the CLI inside, signed
./build.sh --debug           # debug build of the app
./build.sh --install --run   # build, copy to /Applications, launch
```

| Flag | Meaning |
|---|---|
| `--debug` | Debug build of the app (the CLI is always built in release: it walks the whole home folder) |
| `--dist` | Universal build (arm64 + x86_64), secure timestamp for notarization. Uses `rustup` for the x86_64 standard library |
| `--clean` | Wipe `app/.build` and `target/` first |
| `--install` | Quit a running copy and copy the app to `/Applications` |
| `--run` | Launch the app after building or installing |
| `--sign-id=ID` | Signing identity (name or SHA-1). Default: the first `Developer ID Application` identity in the keychain |
| `--version=X.Y.Z` | Bundle version. Default: `version` in `Cargo.toml`, which the app and the CLI share |

Builds are signed with Developer ID even locally: Full Disk Access is granted to a code signature, and an ad-hoc signature changes with every build, so the grant would be lost each time. Without an identity, only `--debug` builds fall back to ad-hoc signing.

The app bundle ends up in `app/.build/out/Products/Release/TMIgnore.app` (or `Debug`). Inside it the CLI is `Contents/Helpers/tmignore`, not `Contents/MacOS`: on a case-insensitive volume `tmignore` and `TMIgnore` would be the same file.

## Checks

```bash
make check   # everything below, then the tests
make fmt     # rustfmt and swift-format, in place
```

| Target | What it runs |
|---|---|
| `cli-lint` | rustfmt check, Clippy with `pedantic`, the lints in `Cargo.toml` and the bans in `clippy.toml` (`-D warnings`), cargo-modernize, cargo-machete, cargo-deny (licenses, duplicate crates, sources — `deny.toml`), jscpd |
| `app-lint` | swift-format (`app/.swift-format`) and SwiftLint (`app/.swiftlint.yml`) in strict mode |
| `app-analyze` | SwiftLint's analyzer over a clean build in `bin/analyze`: unused declarations and imports |
| `app-dupes` | jscpd twice: exact copies, then copies with renamed identifiers |
| `cli-test` | `cargo test` |

The rules come from Vial and CarDeck:

- A lint is silenced with `#[expect(lint, reason = "…")]` on the one item that needs it, never with `#[allow]`: an `expect` that is no longer needed is itself a warning.
- A failure is handled or reported. Dropping a result with `let _ =` takes an `#[expect]` that says why.
- What only one module may do is banned everywhere else in `clippy.toml`, with the function to call instead: the exclusion attribute belongs to `src/tmutil.rs`, the home folder to `src/paths.rs`.
- `rust-version` follows the pinned compiler, so cargo-modernize asks for the forms of the Rust in use.

Printing in the CLI goes only through `src/output.rs`, so JSON mode can silence it in one place; the Swift side logs through `os.Logger` and never makes a value public in the log without a reason next to it.

Tools are pinned in the `Makefile` and installed into `bin/tools` on first use: SwiftLint and jscpd as release binaries checked against a SHA-256, the cargo tools with `cargo install --locked`. Rust itself is pinned in `rust-toolchain.toml` and comes from rustup; the Makefile and `build.sh` put rustup ahead of a Homebrew `cargo`.

## How the app talks to the CLI

| Command | Used for |
|---|---|
| `tmignore scan --json` | Scans; prints NDJSON `progress` events every half second, then a `done` event with the result |
| `tmignore check --json` | Once a minute, the folders that changed, NUL-separated on standard input |
| `tmignore status --json` | The last scan's summary (from `state.json`), the interval, whether the old LaunchAgent is installed |
| `tmignore list --json` | The Excluded Folders window |
| `tmignore config show` / `config set KEY JSON` | Settings. `config set` edits `config.toml` in place, keeping comments |
| `tmignore uninstall` | Removes the LaunchAgent from `tmignore install` on first launch: the app schedules scans itself |

A scan takes an exclusive lock on `~/.config/tmignore/scan.lock`; a second one exits with code 75 and the app retries later.

The app scans when `service_interval_seconds` (from `config.toml`) has passed since the last finished scan recorded in `state.json`, so scans run from the CLI count too. It checks once a minute and after wake.

## Layout

| Path | Contents |
|---|---|
| `src/` | The CLI: walk, sentinels, ignore files, xattr exclusions, state |
| `app/Sources/TMIgnore/AppModel.swift` | App state and the scan scheduler |
| `app/Sources/TMIgnore/Services/Core.swift` | Runs the bundled CLI and decodes its JSON |
| `app/Sources/TMIgnore/Services/ChangeChecker.swift`, `FolderChanges.swift` | Read the FSEvents journal between scans and check what changed |
| `app/Sources/TMIgnore/Services/FullDiskAccess.swift` | Detects Full Disk Access and opens its settings pane |
| `app/Sources/TMIgnore/Views` | The menu bar panel and the Excluded Folders window |
| `scripts/make-icon.swift`, `scripts/build-icon.sh` | Draw the app icon and pack `AppIcon.icns` |

Logs from the app:

```bash
log stream --predicate 'subsystem == "com.lagunovsky.tmignore"'
```

To check the panel layout without clicking, a debug build renders it to a PNG and quits, without scheduling anything:

```bash
TMIGNORE_SNAPSHOT=/tmp/panel.png TMIGNORE_SNAPSHOT_EXPANDED=1 \
  app/.build/out/Products/Debug/TMIgnore.app/Contents/MacOS/TMIgnore
```

## Icons

Both icons come from one glyph, `app/Sources/TMIgnore/Resources/Glyph.svg`: a dashed folder that stays out of the backup, with the Time Machine clock. Its paths sit in two groups, `folder` and `clock`. `scripts/make-icon.swift` draws the glyph in white on the green rounded square for the app icon, and saves it as a vector `StatusIcon.pdf`, which the menu bar shows as a template image. `badgeScale` in the script draws the clock bigger than in the SVG (1.1 now; at 1 the glyph is drawn as is), cutting away the folder's dashes under it. The menu bar PDFs come at their final size, 15 pt high, with each dash nudged by at most a quarter point so its outer edge sits on the Retina pixel grid: left where the SVG puts them, the one-point strokes straddle three pixel rows and look faint. For `StatusIconScanning.pdf`, shown while a scan runs, it draws two refresh arrows where the clock was, with the glyph's stroke width. After changing the glyph:

```bash
swift scripts/make-icon.swift   # → AppIcon-master.png, StatusIcon.pdf, StatusIconScanning.pdf
./scripts/build-icon.sh         # → AppIcon.icns
```

## Releasing

Pushing a tag `vX.Y.Z` runs [`.github/workflows/release.yml`](../.github/workflows/release.yml): it builds a universal app, signs it with Developer ID, notarizes and staples it, and publishes `TMIgnore-X.Y.Z.dmg` as a GitHub release with the `## X.Y.Z` section of [`CHANGELOG.md`](../CHANGELOG.md) as release notes. It also signs the disk image for Sparkle and attaches `appcast.xml`, which installed copies read to find the update. The build number is the commit count, and it is what Sparkle compares.

Before tagging, set `version` in `Cargo.toml` to the same version (the script refuses a mismatch), and rename `## Unreleased` in the changelog to `## X.Y.Z — YYYY-MM-DD`. Changelog entries are for people using the app: one line each, starting with `Added:` or `Fixed:`, saying what changes for them rather than in the code.

```bash
git tag v0.2.0
git push origin v0.2.0
```

Installed copies fetch `https://github.com/lagunovsky/tmignore/releases/latest/download/appcast.xml`, so updates work only while the repository is public.

The workflow needs the same repository secrets as Lucid:

| Secret | Value |
|---|---|
| `DEVELOPER_ID_P12_BASE64` | The Developer ID Application certificate with its private key, exported as `.p12` and base64-encoded |
| `DEVELOPER_ID_P12_PASSWORD` | The password chosen when exporting the `.p12` |
| `NOTARY_KEY_P8_BASE64` | An App Store Connect API key (`.p8`, Developer role), base64-encoded |
| `NOTARY_KEY_ID` | The key's ID |
| `NOTARY_ISSUER_ID` | The issuer ID shown above the list of keys |
| `SPARKLE_ED_PRIVATE_KEY` | Sparkle's EdDSA private key, as `generate_keys -x` exports it |
| `HOMEBREW_TAP_TOKEN` | Optional. A fine-grained token with Contents read and write on `lagunovsky/homebrew-apps`; with it the workflow points the Homebrew cask at the new release |

The app uses the Sparkle key pair from the login keychain (the one Lucid uses); its public half is `SUPublicEDKey` in `Info.plist`.

To release from your own Mac instead:

```bash
NOTARY_PROFILE=<profile> scripts/release.sh 0.2.0   # → dist/TMIgnore-0.2.0.dmg, dist/appcast.xml
```
