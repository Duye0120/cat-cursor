#!/usr/bin/env bash
set -euo pipefail

VERSION="${1:-0.0.1}"
VERSION="${VERSION#v}"
ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
MAC_DIR="$ROOT_DIR/macos"
DIST_DIR="$ROOT_DIR/dist"
APP_BUNDLE="$DIST_DIR/CatCursor.app"

rm -rf "$DIST_DIR"
mkdir -p "$APP_BUNDLE/Contents/MacOS" "$APP_BUNDLE/Contents/Resources"

# Stamp version into AppVersion.swift
sed -i '' "s/static let current = \"[^\"]*\"/static let current = \"$VERSION\"/" "$MAC_DIR/Sources/AppVersion.swift"

SDK_PATH="$(xcrun --sdk macosx --show-sdk-path)"
SOURCES=("$MAC_DIR"/Sources/*.swift)

echo "Building CatCursor v$VERSION (arm64 + x86_64 universal)..."
swiftc -O -swift-version 5 \
  -target arm64-apple-macos11.0 \
  -sdk "$SDK_PATH" \
  -framework Cocoa -framework CoreAudio -framework ImageIO -framework ApplicationServices -framework UniformTypeIdentifiers \
  "${SOURCES[@]}" \
  -o "$DIST_DIR/CatCursor-arm64"

swiftc -O -swift-version 5 \
  -target x86_64-apple-macos11.0 \
  -sdk "$SDK_PATH" \
  -framework Cocoa -framework CoreAudio -framework ImageIO -framework ApplicationServices -framework UniformTypeIdentifiers \
  "${SOURCES[@]}" \
  -o "$DIST_DIR/CatCursor-x86_64"

lipo -create "$DIST_DIR/CatCursor-arm64" "$DIST_DIR/CatCursor-x86_64" -output "$APP_BUNDLE/Contents/MacOS/CatCursor"
rm -f "$DIST_DIR/CatCursor-arm64" "$DIST_DIR/CatCursor-x86_64"
chmod +x "$APP_BUNDLE/Contents/MacOS/CatCursor"

# Copy skins README into app Resources so first launch populates ~/Library/Application Support/CatCursor/skins/README.md
cp "$ROOT_DIR/skins/README.md" "$APP_BUNDLE/Contents/Resources/README.md"

cat > "$APP_BUNDLE/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>CatCursor</string>
  <key>CFBundleDisplayName</key>
  <string>CatCursor</string>
  <key>CFBundleIdentifier</key>
  <string>com.duye0120.catcursor</string>
  <key>CFBundleVersion</key>
  <string>${VERSION}</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundleExecutable</key>
  <string>CatCursor</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>LSMinimumSystemVersion</key>
  <string>11.0</string>
  <key>LSUIElement</key>
  <true/>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
EOF

# Ad-hoc sign universal bundle
codesign --force --deep --sign - "$APP_BUNDLE"

# Create .zip archive (ditto preserves macOS bundle metadata & signatures)
ZIP_OUT="$DIST_DIR/CatCursor-v${VERSION}-macos-universal.zip"
ditto -c -k --sequesterRsrc --keepParent "$APP_BUNDLE" "$ZIP_OUT"

# Create drag-to-Applications .dmg
DMG_STAGE="$DIST_DIR/dmg-stage"
mkdir -p "$DMG_STAGE"
cp -R "$APP_BUNDLE" "$DMG_STAGE/"
ln -s /Applications "$DMG_STAGE/Applications"
DMG_OUT="$DIST_DIR/CatCursor-v${VERSION}-macos-universal.dmg"
hdiutil create -volname "CatCursor v${VERSION}" -srcfolder "$DMG_STAGE" -ov -format UDZO "$DMG_OUT"
rm -rf "$DMG_STAGE"

echo "Built macOS artifacts:"
ls -lh "$ZIP_OUT" "$DMG_OUT"
