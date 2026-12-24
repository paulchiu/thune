#!/bin/sh
# Builds target/Thune.app. Set SIGN_IDENTITY to sign with a certificate instead of ad hoc,
# OUT to build in another folder, and UNIVERSAL=1 to build for Intel as well as Apple silicon.
set -eu
cd "$(dirname "$0")/.."

out=${OUT:-target}
export MACOSX_DEPLOYMENT_TARGET=14.2

if [ "${UNIVERSAL:-}" = 1 ]; then
    set -- aarch64-apple-darwin x86_64-apple-darwin
    cargo build --release --locked --package thune --target-dir "$out" --target "$1" --target "$2"
    lipo -create "$out/$1/release/thune" "$out/$2/release/thune" -output "$out/thune-universal"
    binary=$out/thune-universal
else
    cargo build --release --locked --package thune --target-dir "$out"
    binary=$out/release/thune
fi
version=$(cargo pkgid --package thune | sed 's/.*[#@]//')
app=$out/Thune.app

rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp "$binary" "$app/Contents/MacOS/thune"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleIdentifier</key><string>io.github.paulchiu.thune</string>
    <key>CFBundleName</key><string>Thune</string>
    <key>CFBundleExecutable</key><string>thune</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
    <key>LSUIElement</key><true/>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
plutil -lint -s "$app/Contents/Info.plist"
codesign --force --sign "${SIGN_IDENTITY:--}" "$app"
codesign --verify --strict "$app"
echo "Built $app $version"
