#!/bin/sh
# Builds and checks the release zip in target/dist, leaving target/Thune.app alone.
# With --publish, also tags it, puts it on GitHub and prints the lines the Homebrew cask needs.
set -eu
cd "$(dirname "$0")/.."

version=$(cargo pkgid --package thune | sed 's/.*[#@]//')
tag=v$version
dist=target/dist
zip=$dist/Thune-$version.zip

stop() {
    echo "$1" >&2
    exit 1
}

if [ "${1:-}" = --publish ]; then
    git fetch --quiet --tags origin main
    [ -z "$(git status --porcelain)" ] || stop "Commit or put away your changes first."
    [ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] || stop "Release from an up-to-date main."
    # A published version never changes, so a fix needs a new version number.
    [ -z "$(git tag --list "$tag")" ] || stop "$tag is already published."
fi

# Panic messages hold source paths, which would otherwise name this Mac's user.
export RUSTFLAGS="--remap-path-prefix=$HOME=/build --remap-path-prefix=$PWD=/thune"
OUT=$dist UNIVERSAL=1 ./scripts/bundle.sh
rm -f "$zip"
ditto -c -k --norsrc --noextattr --keepParent "$dist/Thune.app" "$zip"
./scripts/check-release.sh "$zip" "$version"

[ "${1:-}" = --publish ] || exit 0

gh release create "$tag" "$zip" --target "$(git rev-parse HEAD)" --title "Thune $version" --generate-notes
downloaded=$(mktemp -d)
gh release download "$tag" --pattern "$(basename "$zip")" --dir "$downloaded"
cmp "$zip" "$downloaded/$(basename "$zip")"
echo "version \"$version\""
echo "sha256 \"$(shasum -a 256 "$downloaded/$(basename "$zip")" | cut -d ' ' -f 1)\""
