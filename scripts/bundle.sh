#!/bin/sh
# Builds target/Thune.app. Set SIGN_IDENTITY to sign with a certificate instead of ad hoc.
set -eu
cd "$(dirname "$0")/.."

cargo build --release --locked --package thune
version=$(cargo pkgid --package thune | sed 's/.*[#@]//')
app=target/Thune.app

rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp target/release/thune "$app/Contents/MacOS/thune"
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
    <key>LSMinimumSystemVersion</key><string>14.2</string>
    <key>LSUIElement</key><true/>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
plutil -lint -s "$app/Contents/Info.plist"
codesign --force --sign "${SIGN_IDENTITY:--}" "$app"
codesign --verify --strict "$app"
echo "Built $app $version"
