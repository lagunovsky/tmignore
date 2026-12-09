#!/bin/sh
# Downloads a pinned release asset, refuses it unless its SHA-256 matches, and installs one binary
# from it at the versioned path the Makefile asks for. A version bump changes the URL and the hash
# together, so a tool never drifts the way a Homebrew upgrade would.
#
# usage: fetch-tool.sh <url> <sha256> <member-in-archive> <destination>
set -eu

url=$1
sha=$2
member=$3
dest=$4

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

archive="$work/${url##*/}"
curl -fsSL --retry 3 -o "$archive" "$url"

got=$(shasum -a 256 "$archive" | cut -d' ' -f1)
if [ "$got" != "$sha" ]; then
    echo "fetch-tool: SHA-256 mismatch for $url" >&2
    echo "  want $sha" >&2
    echo "  got  $got" >&2
    exit 1
fi

case "$archive" in
    *.zip) unzip -q "$archive" "$member" -d "$work/out" ;;
    *.tar.gz) mkdir "$work/out" && tar -xzf "$archive" -C "$work/out" "$member" ;;
    *) echo "fetch-tool: unknown archive type: $archive" >&2; exit 1 ;;
esac

mkdir -p "$(dirname "$dest")"
mv "$work/out/$member" "$dest"
chmod +x "$dest"
