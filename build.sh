#!/bin/bash
# Builds TMIgnore.app: the Rust CLI (the scanner) bundled into the Swift menu bar app.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$ROOT_DIR"

APP_NAME="TMIgnore"
CLI_IDENTIFIER="com.lagunovsky.tmignore.cli"

CLEAN=false
INSTALL=false
RUN=false
DEBUG=false
DIST=false
SIGN_ID=""
VERSION=""
BUILD_NUMBER=""

usage() {
    cat <<EOF
Usage: $0 [--debug] [--dist] [--clean] [--install] [--run] [--sign-id=ID]
          [--version=X.Y.Z] [--build-number=N]

  --debug           Debug build of the app (the CLI is always built in release)
  --dist            Distribution build: universal (arm64 + x86_64), secure timestamp
                    for notarization
  --clean           Wipe app/.build and the CLI's target/ before building
  --install         Copy the app to /Applications, quitting a running copy first
  --run             Launch the app after build (or after install if --install)
  --sign-id=ID      Codesign identity (CN or SHA-1). Default: first
                    "Developer ID Application" identity.
  --version=X.Y.Z   CFBundleShortVersionString. Default: the version in Cargo.toml
  --build-number=N  CFBundleVersion. Default: the commit count
EOF
}

for arg in "$@"; do
    case "$arg" in
        --clean) CLEAN=true ;;
        --install) INSTALL=true ;;
        --run) RUN=true ;;
        --debug) DEBUG=true ;;
        --dist) DIST=true ;;
        --sign-id=*) SIGN_ID="${arg#--sign-id=}" ;;
        --version=*) VERSION="${arg#--version=}" ;;
        --build-number=*) BUILD_NUMBER="${arg#--build-number=}" ;;
        -h|--help) usage; exit 0 ;;
        *) echo "Unknown flag: $arg"; usage; exit 1 ;;
    esac
done

if $DIST && $DEBUG; then
    echo "Error: --dist and --debug can't be combined"
    exit 1
fi

# The app and the CLI ship together, so they share the version in Cargo.toml
if [[ -z "$VERSION" ]]; then
    VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
fi
if [[ -z "$BUILD_NUMBER" ]]; then
    BUILD_NUMBER="$(git rev-list --count HEAD 2>/dev/null || echo 1)"
fi

if $CLEAN; then
    echo "Cleaning..."
    rm -rf app/.build target
fi

export MACOSX_DEPLOYMENT_TARGET=13.0

# --- CLI ---------------------------------------------------------------------

if $DIST; then
    # Cross-compiling needs rustup's standard libraries (rust-toolchain.toml lists both
    # targets); Homebrew keeps rustup's cargo out of PATH behind its own, so put it first
    for dir in /opt/homebrew/opt/rustup/bin "$HOME/.cargo/bin"; do
        if [[ -x "$dir/rustup" ]]; then
            export PATH="$dir:$PATH"
            break
        fi
    done
    for target in aarch64-apple-darwin x86_64-apple-darwin; do
        echo "Building tmignore CLI ($target)..."
        cargo build --release --locked --target "$target"
    done
    mkdir -p target/universal
    lipo -create -output target/universal/tmignore \
        target/aarch64-apple-darwin/release/tmignore \
        target/x86_64-apple-darwin/release/tmignore
    CLI_BIN="target/universal/tmignore"
else
    echo "Building tmignore CLI..."
    cargo build --release --locked
    CLI_BIN="target/release/tmignore"
fi

# --- App ---------------------------------------------------------------------

if $DEBUG; then
    SWIFT_ARGS=(-c debug -Xswiftc -DDEBUG)
else
    SWIFT_ARGS=(-c release)
fi
if $DIST; then
    SWIFT_ARGS+=(--arch arm64 --arch x86_64)
fi

echo "Building $APP_NAME (${SWIFT_ARGS[*]})..."
(cd app && swift build "${SWIFT_ARGS[@]}")
BUILD_DIR="$(cd app && swift build "${SWIFT_ARGS[@]}" --show-bin-path)"

APP_DIR="$BUILD_DIR/$APP_NAME.app"
CONTENTS_DIR="$APP_DIR/Contents"
MACOS_DIR="$CONTENTS_DIR/MacOS"
HELPERS_DIR="$CONTENTS_DIR/Helpers"
RESOURCES_DIR="$CONTENTS_DIR/Resources"
FRAMEWORKS_DIR="$CONTENTS_DIR/Frameworks"
APP_RESOURCES="app/Sources/TMIgnore/Resources"

echo "Assembling app bundle..."
rm -rf "$APP_DIR"
mkdir -p "$MACOS_DIR" "$HELPERS_DIR" "$RESOURCES_DIR" "$FRAMEWORKS_DIR"

cp "$BUILD_DIR/$APP_NAME" "$MACOS_DIR/$APP_NAME"
# Helpers/, not MacOS/: on a case-insensitive volume `tmignore` and `TMIgnore` collide
cp "$CLI_BIN" "$HELPERS_DIR/tmignore"
ditto "$BUILD_DIR/Sparkle.framework" "$FRAMEWORKS_DIR/Sparkle.framework"
cp "$APP_RESOURCES/Info.plist" "$CONTENTS_DIR/Info.plist"
cp "$APP_RESOURCES/Credits.rtf" "$RESOURCES_DIR/Credits.rtf"
cp "$APP_RESOURCES/AppIcon.icns" "$RESOURCES_DIR/AppIcon.icns"
cp "$APP_RESOURCES/StatusIcon.pdf" "$RESOURCES_DIR/StatusIcon.pdf"
cp "$APP_RESOURCES/StatusIconScanning.pdf" "$RESOURCES_DIR/StatusIconScanning.pdf"
printf 'APPL????' > "$CONTENTS_DIR/PkgInfo"
plutil -replace CFBundleShortVersionString -string "$VERSION" "$CONTENTS_DIR/Info.plist"
plutil -replace CFBundleVersion -string "$BUILD_NUMBER" "$CONTENTS_DIR/Info.plist"
# Readable by everyone regardless of the umask the sources were created with
chmod -R u+rwX,go+rX "$APP_DIR"

# --- Signing -----------------------------------------------------------------
# Full Disk Access is granted to a code signature: an ad-hoc signature changes
# with every build, and the grant is lost each time. Use Developer ID.
if [[ -z "$SIGN_ID" ]]; then
    SIGN_ID=$(security find-identity -v -p codesigning 2>/dev/null \
        | grep "Developer ID Application" \
        | head -1 \
        | sed 's/.*"\(.*\)".*/\1/' || true)
fi

if [[ -z "$SIGN_ID" ]]; then
    if $DEBUG; then
        echo "Warning: no signing identity found, signing ad-hoc. Full Disk Access won't survive a rebuild."
        SIGN_ID="-"
    else
        echo "Error: no signing identity found. Install a Developer ID Application certificate or pass --sign-id=ID."
        exit 1
    fi
fi

# Notarization requires a secure timestamp; local builds skip the round trip to Apple
if $DIST; then
    TIMESTAMP="--timestamp"
else
    TIMESTAMP="--timestamp=none"
fi

echo "Signing with: $SIGN_ID"
sign() {
    codesign --force --sign "$SIGN_ID" --options runtime "$TIMESTAMP" "$@"
}
# Inside out, as Sparkle's documentation lists it; the Downloader keeps its own entitlements
SPARKLE="$FRAMEWORKS_DIR/Sparkle.framework/Versions/B"
sign "$SPARKLE/XPCServices/Installer.xpc"
sign --preserve-metadata=entitlements "$SPARKLE/XPCServices/Downloader.xpc"
sign "$SPARKLE/Autoupdate"
sign "$SPARKLE/Updater.app"
sign "$FRAMEWORKS_DIR/Sparkle.framework"
sign --identifier "$CLI_IDENTIFIER" "$HELPERS_DIR/tmignore"
sign "$APP_DIR"

echo "Build complete: $APP_DIR ($VERSION, build $BUILD_NUMBER)"

if $INSTALL; then
    APP_DST="/Applications/$APP_NAME.app"

    if pgrep -x "$APP_NAME" >/dev/null; then
        echo "Quitting running $APP_NAME..."
        osascript -e "tell application id \"com.lagunovsky.tmignore\" to quit" >/dev/null 2>&1 || killall "$APP_NAME" 2>/dev/null || true
        for _ in 1 2 3 4 5 6 7 8 9 10; do
            pgrep -x "$APP_NAME" >/dev/null || break
            sleep 0.3
        done
    fi

    echo "Installing $APP_DST..."
    rm -rf "$APP_DST"
    ditto "$APP_DIR" "$APP_DST"
fi

if $RUN; then
    if $INSTALL; then
        open "/Applications/$APP_NAME.app"
    else
        open "$APP_DIR"
    fi
fi
