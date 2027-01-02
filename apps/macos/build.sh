#!/bin/sh
# Builds "target/Gukhanmun Lens.app" and signs it with $CODESIGN_IDENTITY, the first valid identity, or ad hoc.
set -eu
cd "$(dirname "$0")/../.."

cargo build --release --locked -p lens-ffi

app="target/Gukhanmun Lens.app"
contents="$app/Contents"
rm -rf "$app" target/AppIcon.iconset
mkdir -p "$contents/MacOS" "$contents/Helpers" "$contents/Resources" target/AppIcon.iconset
licenses="$contents/Resources/licenses"
mkdir -p "$licenses/gukhanmun" "$licenses/models"

swiftc -O -swift-version 6 -target arm64-apple-macosx14.0 \
    -import-objc-header crates/lens-ffi/lens.h apps/macos/*.swift \
    target/release/liblens_ffi.a -framework Foundation -framework CoreML \
    -o "$contents/MacOS/Gukhanmun Lens"

# The cargo build downloads the archive and checks its hash.
gukhanmun=.cache/gukhanmun-aarch64-apple-darwin.tar.bz2
tar -xjf $gukhanmun -C "$contents/Helpers" gukhanmun
tar -xjf $gukhanmun -C "$licenses/gukhanmun" LICENSE NOTICE.md
cp LICENSE "$licenses/"
cp crates/lens-ocr/coreml/LICENSE crates/lens-ocr/coreml/NOTICE.md "$licenses/models/"
cp -R crates/lens-gukhanmun/readings.gukfst crates/lens-ocr/coreml/*.mlmodelc "$contents/Resources/"

for size in 16 32 128; do
    sips -z $size $size apps/extension/public/icon.png --out target/AppIcon.iconset/icon_${size}x$size.png >/dev/null
    sips -z $((size * 2)) $((size * 2)) apps/extension/public/icon.png \
        --out target/AppIcon.iconset/icon_${size}x$size@2x.png >/dev/null
done
iconutil -c icns target/AppIcon.iconset -o "$contents/Resources/AppIcon.icns"

version=$(sh scripts/headver2.sh current 2>/dev/null || true)
version=${version:-0.0.0}

cat >"$contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleIdentifier</key>
    <string>dev.chann.gukhanmun-lens</string>
    <key>CFBundleName</key>
    <string>Gukhanmun Lens</string>
    <key>CFBundleExecutable</key>
    <string>Gukhanmun Lens</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>$version</string>
    <key>CFBundleVersion</key>
    <string>$version</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>CFBundleDevelopmentRegion</key>
    <string>ko</string>
    <key>LSUIElement</key>
    <true/>
    <key>LSMinimumSystemVersion</key>
    <string>14.0</string>
</dict>
</plist>
EOF

# The same identity every time keeps the screen recording permission from one build to the next.
identity=${CODESIGN_IDENTITY:-$(security find-identity -v -p codesigning | grep -v REVOKED |
    awk '$1 ~ /^[0-9]+\)$/ { print $2; exit }')}
codesign --force --sign "${identity:--}" "$contents/Helpers/gukhanmun"
codesign --force --sign "${identity:--}" "$app"
echo "$app $version"
