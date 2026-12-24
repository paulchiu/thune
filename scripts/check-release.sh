#!/bin/sh
# Checks that a release zip unpacks to a signed, universal Thune.app with nothing private in it.
# Usage: scripts/check-release.sh <zip> <version>
set -eu
zip=$1
version=$2
failures=0

fail() {
    echo "FAIL: $1"
    failures=$((failures + 1))
}

expect() {
    [ "$2" = "$3" ] || fail "$1 is \"$2\", expected \"$3\""
}

folder=$(mktemp -d)
ditto -x -k "$zip" "$folder"
app=$folder/Thune.app
binary=$app/Contents/MacOS/thune

plist() {
    plutil -extract "$1" raw "$app/Contents/Info.plist"
}

minimum_macos() {
    vtool -arch "$1" -show-build "$binary" |
        awk '$1 == "minos" || $1 == "version" { print $2; exit }'
}

expect "The top level of the zip" "$(ls -A "$folder")" "Thune.app"
codesign --verify --strict --all-architectures "$app" || fail "the signature did not survive"
expect "The version" "$(plist CFBundleShortVersionString)" "$version"

for arch in arm64 x86_64; do
    if ! lipo "$binary" -verify_arch "$arch"; then
        fail "there is no $arch build"
        continue
    fi
    expect "The minimum macOS of the $arch build" "$(minimum_macos $arch)" "$(plist LSMinimumSystemVersion)"
    # Bad arguments print the usage and stop, so this loads the app without sound or permission.
    said=$(arch "-$arch" "$binary" --not-an-option 2>&1 || true)
    case $said in
        usage:*) echo "Ran the $arch build" ;;
        *) echo "Could not run the $arch build on this Mac" ;;
    esac
done

if grep -rqaF /Users/ "$app"; then
    fail "it holds a path from someone's home folder"
fi

[ "$failures" -eq 0 ] || exit 1
echo "$zip passed every check"
