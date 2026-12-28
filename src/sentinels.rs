use std::collections::HashMap;

/// Built-in list of (directory, sentinel-file) pairs. A directory is
/// excluded from Time Machine only if the sentinel file is present in
/// the same parent directory.
pub const BUILTIN_SENTINELS: &[(&str, &str)] = &[
    (".build", "Package.swift"),
    (".build", "mix.exs"),
    (".angular", "angular.json"),
    (".cxx", "build.gradle"),
    (".cxx", "build.gradle.kts"),
    (".gradle", "build.gradle"),
    (".gradle", "build.gradle.kts"),
    (".gradle", "settings.gradle"),
    (".gradle", "settings.gradle.kts"),
    (".kotlin", "build.gradle.kts"),
    (".kotlin", "settings.gradle.kts"),
    (".next", "package.json"),
    (".nuxt", "package.json"),
    (".svelte-kit", "package.json"),
    (".turbo", "package.json"),
    (".zig-cache", "build.zig"),
    (".dart_tool", "pubspec.yaml"),
    (".packages", "pubspec.yaml"),
    (".stack-work", "stack.yaml"),
    (".tox", "tox.ini"),
    (".nox", "noxfile.py"),
    (".vagrant", "Vagrantfile"),
    (".venv", "requirements.txt"),
    (".venv", "pyproject.toml"),
    (".parcel-cache", "package.json"),
    (".terraform.d", ".terraformrc"),
    (".terragrunt-cache", "terragrunt.hcl"),
    ("Carthage", "Cartfile"),
    ("Pods", "Podfile"),
    ("bower_components", "bower.json"),
    ("build", "build.gradle"),
    ("build", "build.gradle.kts"),
    ("build", "pubspec.yaml"),
    ("build", "setup.py"),
    ("cdk.out", "cdk.json"),
    ("deps", "mix.exs"),
    ("dist", "setup.py"),
    ("node_modules", "package.json"),
    ("target", "Cargo.toml"),
    ("target", "pom.xml"),
    ("target", "build.sbt"),
    ("target", "plugins.sbt"),
    ("vendor", "composer.json"),
    ("vendor", "Gemfile"),
    ("vendor", "go.mod"),
    ("venv", "requirements.txt"),
    ("zig-out", "build.zig"),
];

/// Built-in package manager cache paths. Paths are relative to $HOME and
/// include both macOS-specific (`~/Library/Caches/...`) and XDG/Linux-style
/// (`~/.cache/...`) locations — some tools write to XDG even on macOS
/// (puppeteer, uv, huggingface, corepack). Excluded unconditionally, without
/// a sentinel check. Non-existent paths are skipped.
pub const BUILTIN_CACHE_PATHS: &[&str] = &[
    // Anything under the XDG cache folder is safe to delete by definition
    "~/.cache",
    // Node.js / JS ecosystem
    "~/.npm",                                          // npm cache
    "~/Library/Caches/Yarn",                           // Yarn Classic (macOS)
    "~/.yarn/berry/cache",                             // Yarn Berry global cache (if enabled)
    "~/Library/pnpm/store",                            // pnpm v7+ (macOS)
    "~/.pnpm-store",                                   // pnpm legacy
    "~/.bun/install/cache",                            // Bun
    "~/.cache/node/corepack",                          // Corepack (cross-platform)
    "~/Library/Caches/deno",                           // Deno (macOS)
    "~/Library/Application Support/fnm/node-versions", // fnm Node installs
    "~/.nvm/versions",                                 // nvm Node installs
    // Browser automation
    "~/.cache/puppeteer", // Puppeteer (cross-platform, even on macOS)
    "~/Library/Caches/ms-playwright", // Playwright (macOS)
    // Rust
    "~/.cargo/registry",    // crates.io cache
    "~/.cargo/git",         // git deps checkouts
    "~/.rustup/toolchains", // rustup toolchains
    // Go
    "~/go/pkg/mod",              // GOMODCACHE
    "~/Library/Caches/go-build", // GOCACHE (macOS)
    // Python
    "~/Library/Caches/pip",      // pip (macOS)
    "~/Library/Caches/pypoetry", // Poetry (macOS)
    "~/.cache/uv",               // uv (cross-platform)
    // JVM (Java/Scala/Kotlin)
    "~/.gradle/caches",        // Gradle
    "~/.gradle/daemon",        // Gradle daemon logs and registry
    "~/.gradle/native",        // Gradle native libraries
    "~/.gradle/wrapper/dists", // Gradle distributions the wrapper downloads
    "~/.m2/repository",        // Maven local repo
    "~/.ivy2/cache",           // Ivy (sbt)
    "~/.sbt/boot",             // sbt boot (Scala dists)
    // PHP
    "~/Library/Caches/composer", // Composer (macOS)
    // .NET
    "~/.nuget/packages",   // NuGet global packages
    "~/.nuget/http-cache", // NuGet HTTP cache
    // iOS / Xcode / CocoaPods
    "~/Library/Caches/CocoaPods", // CocoaPods download cache (macOS)
    "~/.cocoapods/repos",         // CocoaPods spec repos (~2GB)
    "~/Library/Developer/Xcode/DerivedData", // Xcode build products
    "~/Library/Developer/Xcode/iOS DeviceSupport", // re-copied from devices
    // Dart / Flutter
    "~/.pub-cache",
    // Haskell
    "~/.stack",       // GHC + snapshots (toolchain-ish)
    "~/.cabal/store", // cabal store
    // Elixir
    "~/.mix",
    "~/.hex/packages",
    // Embedded
    "~/.platformio/packages", // PlatformIO toolchains and frameworks
    "~/.platformio/.cache",   // PlatformIO downloads
    "~/.espressif",           // ESP-IDF, its toolchains and Python env
    // Containers
    "~/.docker/scout", // Docker Scout SBOM cache
    // ML / AI
    "~/.cache/huggingface", // HuggingFace models/datasets
    // mole (macOS cleanup tool)
    "~/.cache/mole",
    // IDE extensions (reinstalled via marketplace / Settings Sync)
    "~/.vscode/extensions",
    "~/.vscode-insiders/extensions",
    "~/.vscode-server/extensions",
    "~/.cursor/extensions",
    "~/.windsurf/extensions",
    "~/.antigravity/extensions",
];

/// Build a `Map<dir_name, Vec<sentinel_file>>` for fast lookups during walk.
/// A single name may map to multiple sentinels (e.g. `target` can be
/// confirmed by Cargo.toml, pom.xml, or build.sbt).
pub fn build_sentinel_map(extra: &[(String, String)]) -> HashMap<String, Vec<String>> {
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    for (dir, sentinel) in BUILTIN_SENTINELS {
        map.entry((*dir).to_string())
            .or_default()
            .push((*sentinel).to_string());
    }
    for (dir, sentinel) in extra {
        map.entry(dir.clone()).or_default().push(sentinel.clone());
    }
    map
}
