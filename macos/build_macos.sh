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
  -framework Cocoa -framework CoreAudio -framework ImageIO -framework ApplicationServices -framework UniformTypeIdentifiers -framework Carbon \
  "${SOURCES[@]}" \
  -o "$DIST_DIR/CatCursor-arm64"

swiftc -O -swift-version 5 \
  -target x86_64-apple-macos11.0 \
  -sdk "$SDK_PATH" \
  -framework Cocoa -framework CoreAudio -framework ImageIO -framework ApplicationServices -framework UniformTypeIdentifiers -framework Carbon \
  "${SOURCES[@]}" \
  -o "$DIST_DIR/CatCursor-x86_64"

lipo -create "$DIST_DIR/CatCursor-arm64" "$DIST_DIR/CatCursor-x86_64" -output "$APP_BUNDLE/Contents/MacOS/CatCursor"
rm -f "$DIST_DIR/CatCursor-arm64" "$DIST_DIR/CatCursor-x86_64"
chmod +x "$APP_BUNDLE/Contents/MacOS/CatCursor"

# Copy skins README into app Resources so first launch populates ~/Library/Application Support/CatCursor/skins/README.md
cp "$ROOT_DIR/skins/README.md" "$APP_BUNDLE/Contents/Resources/README.md"

# Generate native macOS AppIcon.icns (adorable die-cut black cat with golden eyes on soft cream rounded squircle)
ICONSET_DIR="$DIST_DIR/AppIcon.iconset"
mkdir -p "$ICONSET_DIR"
swift - "$ICONSET_DIR" <<'SWIFT_ICON'
import Cocoa

let outDir = CommandLine.arguments[1]
let specs: [(Int, String)] = [
    (16, "icon_16x16.png"), (32, "icon_16x16@2x.png"),
    (32, "icon_32x32.png"), (64, "icon_32x32@2x.png"),
    (128, "icon_128x128.png"), (256, "icon_128x128@2x.png"),
    (256, "icon_256x256.png"), (512, "icon_256x256@2x.png"),
    (512, "icon_512x512.png"), (1024, "icon_512x512@2x.png")
]

for (px, name) in specs {
    let cs = CGColorSpaceCreateDeviceRGB()
    guard let ctx = CGContext(data: nil, width: px, height: px, bitsPerComponent: 8, bytesPerRow: px * 4, space: cs, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { continue }
    let s = CGFloat(px) / 1024.0
    // Rounded macOS icon background (soft warm cream)
    let bgRect = CGRect(x: 92 * s, y: 92 * s, width: 840 * s, height: 840 * s)
    let bgPath = CGPath(roundedRect: bgRect, cornerWidth: 190 * s, cornerHeight: 190 * s, transform: nil)
    ctx.addPath(bgPath)
    ctx.setFillColor(CGColor(red: 0.96, green: 0.95, blue: 0.93, alpha: 1))
    ctx.fillPath()

    // Golden floor oval accent
    ctx.setFillColor(CGColor(red: 0.96, green: 0.76, blue: 0.24, alpha: 1))
    ctx.fillEllipse(in: CGRect(x: 220 * s, y: 180 * s, width: 584 * s, height: 180 * s))

    // Two-pass die-cut white sticker border + black cat
    for isOutline in [true, false] {
        let b: CGFloat = isOutline ? 48 * s : 0
        ctx.setFillColor(isOutline ? CGColor(red: 1, green: 1, blue: 1, alpha: 1) : CGColor(red: 0.08, green: 0.08, blue: 0.09, alpha: 1))
        ctx.setStrokeColor(isOutline ? CGColor(red: 1, green: 1, blue: 1, alpha: 1) : CGColor(red: 0.08, green: 0.08, blue: 0.09, alpha: 1))
        ctx.setLineCap(.round)
        ctx.setLineJoin(.round)

        // Tail
        ctx.setLineWidth((isOutline ? 100 : 48) * s)
        ctx.beginPath()
        ctx.move(to: CGPoint(x: 410 * s, y: 310 * s))
        ctx.addQuadCurve(to: CGPoint(x: 245 * s, y: 480 * s), control: CGPoint(x: 235 * s, y: 290 * s))
        ctx.strokePath()

        // Seated body
        let bodyRect = CGRect(x: 365 * s, y: 255 * s, width: 294 * s, height: 280 * s).insetBy(dx: -b * 0.5, dy: -b * 0.5)
        ctx.addPath(CGPath(roundedRect: bodyRect, cornerWidth: 120 * s, cornerHeight: 120 * s, transform: nil))
        ctx.fillPath()

        // Head
        let hr = 152 * s + b * 0.5
        let hc = CGPoint(x: 512 * s, y: 585 * s)
        ctx.fillEllipse(in: CGRect(x: hc.x - hr, y: hc.y - hr * 0.9, width: hr * 2, height: hr * 1.8))

        // Ears
        for side: CGFloat in [-1, 1] {
            ctx.beginPath()
            ctx.move(to: CGPoint(x: hc.x + side * 126 * s, y: hc.y + 68 * s))
            ctx.addLine(to: CGPoint(x: hc.x + side * 102 * s, y: hc.y + 235 * s))
            ctx.addLine(to: CGPoint(x: hc.x + side * 18 * s, y: hc.y + 102 * s))
            ctx.closePath()
            if isOutline { ctx.setLineWidth(b); ctx.drawPath(using: .fillStroke) } else { ctx.fillPath() }
        }
    }

    // Iconic golden eyes
    for ex: CGFloat in [454 * s, 570 * s] {
        ctx.setFillColor(CGColor(red: 0.96, green: 0.78, blue: 0.22, alpha: 1))
        ctx.fillEllipse(in: CGRect(x: ex - 42 * s, y: 558 * s, width: 84 * s, height: 84 * s))
        ctx.setFillColor(CGColor(red: 0.06, green: 0.06, blue: 0.07, alpha: 1))
        ctx.fillEllipse(in: CGRect(x: ex - 22 * s, y: 578 * s, width: 44 * s, height: 44 * s))
    }

    if let cg = ctx.makeImage() {
        let rep = NSBitmapImageRep(cgImage: cg)
        if let png = rep.representation(using: .png, properties: [:]) {
            try? png.write(to: URL(fileURLWithPath: outDir).appendingPathComponent(name))
        }
    }
}
SWIFT_ICON
iconutil -c icns "$ICONSET_DIR" -o "$APP_BUNDLE/Contents/Resources/AppIcon.icns"
rm -rf "$ICONSET_DIR"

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
  <key>CFBundleIconFile</key>
  <string>AppIcon</string>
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
