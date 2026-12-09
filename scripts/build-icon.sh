#!/bin/bash
# Build AppIcon.icns from the 1024×1024 master PNG drawn by make-icon.swift:
#   swift scripts/make-icon.swift
#   ./scripts/build-icon.sh
set -e

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
cd "$ROOT_DIR"

MASTER="app/Sources/TMIgnore/Resources/AppIcon-master.png"
ICNS_OUT="app/Sources/TMIgnore/Resources/AppIcon.icns"

if [[ ! -f "$MASTER" ]]; then
    echo "Error: $MASTER not found. Run scripts/make-icon.swift first."
    exit 1
fi

# Sanity check: must be 1024×1024.
W=$(sips -g pixelWidth  "$MASTER" | awk '/pixelWidth/{print $2}')
H=$(sips -g pixelHeight "$MASTER" | awk '/pixelHeight/{print $2}')
if [[ "$W" != "1024" || "$H" != "1024" ]]; then
    echo "Error: $MASTER must be 1024×1024 (got ${W}×${H})"
    exit 1
fi

TMP_OUT="$(mktemp -d)"
trap 'rm -rf "$TMP_OUT"' EXIT
ICONSET="$TMP_OUT/AppIcon.iconset"
mkdir -p "$ICONSET"

echo "Generating iconset from $MASTER..."
sips -z 16 16     "$MASTER" --out "$ICONSET/icon_16x16.png"      >/dev/null
sips -z 32 32     "$MASTER" --out "$ICONSET/icon_16x16@2x.png"   >/dev/null
sips -z 32 32     "$MASTER" --out "$ICONSET/icon_32x32.png"      >/dev/null
sips -z 64 64     "$MASTER" --out "$ICONSET/icon_32x32@2x.png"   >/dev/null
sips -z 128 128   "$MASTER" --out "$ICONSET/icon_128x128.png"    >/dev/null
sips -z 256 256   "$MASTER" --out "$ICONSET/icon_128x128@2x.png" >/dev/null
sips -z 256 256   "$MASTER" --out "$ICONSET/icon_256x256.png"    >/dev/null
sips -z 512 512   "$MASTER" --out "$ICONSET/icon_256x256@2x.png" >/dev/null
sips -z 512 512   "$MASTER" --out "$ICONSET/icon_512x512.png"    >/dev/null
cp                "$MASTER"        "$ICONSET/icon_512x512@2x.png"

echo "Packing .icns..."
iconutil -c icns "$ICONSET" -o "$ICNS_OUT"
echo "Wrote $ICNS_OUT ($(du -h "$ICNS_OUT" | cut -f1))"
