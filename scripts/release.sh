#!/bin/bash
# Builds a universal, signed and notarized TMIgnore.app and packs it into dist/TMIgnore-<version>.dmg.
#
# Usage: scripts/release.sh <version>
#
# Notarization credentials, one of:
#   NOTARY_KEY_PATH, NOTARY_KEY_ID, NOTARY_ISSUER_ID   App Store Connect API key (used in CI)
#   NOTARY_PROFILE                                     profile saved with `xcrun notarytool store-credentials`
#
# Update signing: SPARKLE_KEY_PATH, a file with Sparkle's EdDSA private key (used in CI);
# without it sign_update takes the key from the login keychain.
#
# Also writes dist/notes.md (the version's CHANGELOG.md section) and dist/appcast.xml.
set -euo pipefail

VERSION="${1:?Usage: $0 <version>}"
ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT_DIR"

if [[ -n "${NOTARY_PROFILE:-}" ]]; then
    NOTARY_AUTH=(--keychain-profile "$NOTARY_PROFILE")
elif [[ -n "${NOTARY_KEY_PATH:-}" ]]; then
    NOTARY_AUTH=(--key "$NOTARY_KEY_PATH" --key-id "${NOTARY_KEY_ID:?}" --issuer "${NOTARY_ISSUER_ID:?}")
else
    echo "Error: set NOTARY_PROFILE, or NOTARY_KEY_PATH + NOTARY_KEY_ID + NOTARY_ISSUER_ID" >&2
    exit 1
fi

SIGN_ID="$(security find-identity -v -p codesigning | grep "Developer ID Application" | head -1 | sed 's/.*"\(.*\)".*/\1/')"
if [[ -z "$SIGN_ID" ]]; then
    echo "Error: no Developer ID Application identity in the keychain" >&2
    exit 1
fi

notarize() {
    local file="$1" result status
    echo "Notarizing $(basename "$file")..."
    result="$(xcrun notarytool submit "$file" "${NOTARY_AUTH[@]}" --wait --output-format json)"
    status="$(plutil -extract status raw -o - - <<<"$result")"
    if [[ "$status" != "Accepted" ]]; then
        echo "Notarization failed: $status" >&2
        xcrun notarytool log "$(plutil -extract id raw -o - - <<<"$result")" "${NOTARY_AUTH[@]}" >&2 || true
        exit 1
    fi
}

CARGO_VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
if [[ "$CARGO_VERSION" != "$VERSION" ]]; then
    echo "Error: Cargo.toml has version $CARGO_VERSION, releasing $VERSION. The app and the CLI share it." >&2
    exit 1
fi

# Headings are "## 1.2.3 — 2026-12-09"; rename "## Unreleased" before tagging
NOTES="$(awk -v v="$VERSION" '/^## / { found = index($0, "## " v " ") == 1; next } found' CHANGELOG.md)"
if [[ -z "${NOTES//[[:space:]]/}" ]]; then
    echo "Error: CHANGELOG.md has no section for $VERSION" >&2
    exit 1
fi

BUILD_NUMBER="$(git rev-list --count HEAD)"
./build.sh --clean --dist --sign-id="$SIGN_ID" --version="$VERSION" --build-number="$BUILD_NUMBER"
APP="$(cd app && swift build -c release --arch arm64 --arch x86_64 --show-bin-path)/TMIgnore.app"

DIST_DIR="$ROOT_DIR/dist"
rm -rf "$DIST_DIR"
mkdir -p "$DIST_DIR"

# The app gets its own ticket, so it opens offline once copied out of the disk image
ditto -c -k --keepParent "$APP" "$DIST_DIR/TMIgnore.zip"
notarize "$DIST_DIR/TMIgnore.zip"
rm "$DIST_DIR/TMIgnore.zip"
xcrun stapler staple "$APP"

echo "Creating disk image..."
STAGING="$DIST_DIR/dmg"
mkdir -p "$STAGING"
ditto "$APP" "$STAGING/TMIgnore.app"
ln -s /Applications "$STAGING/Applications"
DMG="$DIST_DIR/TMIgnore-$VERSION.dmg"
hdiutil create -volname "TMIgnore" -srcfolder "$STAGING" -fs HFS+ -format UDZO -ov "$DMG" >/dev/null
rm -rf "$STAGING"

codesign --force --sign "$SIGN_ID" --timestamp "$DMG"
notarize "$DMG"
xcrun stapler staple "$DMG"

spctl --assess --type open --context context:primary-signature --verbose "$DMG"

echo "Writing appcast..."
SIGN_UPDATE=(app/.build/artifacts/sparkle/Sparkle/bin/sign_update)
if [[ -n "${SPARKLE_KEY_PATH:-}" ]]; then
    SIGN_UPDATE+=(--ed-key-file "$SPARKLE_KEY_PATH")
fi
ENCLOSURE_SIGNATURE="$("${SIGN_UPDATE[@]}" "$DMG")"  # sparkle:edSignature="…" length="…"

printf '%s\n' "$NOTES" > "$DIST_DIR/notes.md"
# The changelog is a plain list; Sparkle shows the notes as HTML
NOTES_HTML="$(printf '%s\n' "$NOTES" \
    | sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g' \
    | sed -E -e 's/`([^`]*)`/<code>\1<\/code>/g' -e 's/\*\*([^*]*)\*\*/<b>\1<\/b>/g' -e 's/^- (.*)/<li>\1<\/li>/' -e '/^[[:space:]]*$/d' \
    -e '/^<li>/!s/.*/<p>&<\/p>/')"

cat > "$DIST_DIR/appcast.xml" <<EOF
<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
  <channel>
    <title>TMIgnore</title>
    <item>
      <title>TMIgnore $VERSION</title>
      <pubDate>$(LC_ALL=C date -u '+%a, %d %b %Y %H:%M:%S +0000')</pubDate>
      <sparkle:version>$BUILD_NUMBER</sparkle:version>
      <sparkle:shortVersionString>$VERSION</sparkle:shortVersionString>
      <sparkle:minimumSystemVersion>13.0</sparkle:minimumSystemVersion>
      <sparkle:fullReleaseNotesLink>https://github.com/lagunovsky/tmignore/releases/tag/v$VERSION</sparkle:fullReleaseNotesLink>
      <description><![CDATA[<ul>
$NOTES_HTML
</ul>]]></description>
      <enclosure url="https://github.com/lagunovsky/tmignore/releases/download/v$VERSION/TMIgnore-$VERSION.dmg" type="application/octet-stream" $ENCLOSURE_SIGNATURE />
    </item>
  </channel>
</rss>
EOF
xmllint --noout "$DIST_DIR/appcast.xml"

echo "Release image: $DMG"
