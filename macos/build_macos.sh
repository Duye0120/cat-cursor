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
  -framework Cocoa -framework SwiftUI -framework CoreAudio -framework ImageIO -framework ApplicationServices -framework UniformTypeIdentifiers -framework Carbon \
  "${SOURCES[@]}" \
  -o "$DIST_DIR/CatCursor-arm64"

swiftc -O -swift-version 5 \
  -target x86_64-apple-macos11.0 \
  -sdk "$SDK_PATH" \
  -framework Cocoa -framework SwiftUI -framework CoreAudio -framework ImageIO -framework ApplicationServices -framework UniformTypeIdentifiers -framework Carbon \
  "${SOURCES[@]}" \
  -o "$DIST_DIR/CatCursor-x86_64"

lipo -create "$DIST_DIR/CatCursor-arm64" "$DIST_DIR/CatCursor-x86_64" -output "$APP_BUNDLE/Contents/MacOS/CatCursor"
rm -f "$DIST_DIR/CatCursor-arm64" "$DIST_DIR/CatCursor-x86_64"
chmod +x "$APP_BUNDLE/Contents/MacOS/CatCursor"

# Copy skins README into app Resources so first launch populates ~/Library/Application Support/CatCursor/skins/README.md
cp "$ROOT_DIR/skins/README.md" "$APP_BUNDLE/Contents/Resources/README.md"

# Install macOS AppIcon.icns directly from Muse-designed assets/AppIcon.icns (fallback to assets/AppIcon.png)
if [ -f "$ROOT_DIR/assets/AppIcon.icns" ]; then
    cp "$ROOT_DIR/assets/AppIcon.icns" "$APP_BUNDLE/Contents/Resources/AppIcon.icns"
else
    ICONSET_DIR="$DIST_DIR/AppIcon.iconset"
    mkdir -p "$ICONSET_DIR"
    APP_ICON_SRC="$ROOT_DIR/assets/AppIcon.png"
    swift - "$APP_ICON_SRC" "$ICONSET_DIR" <<'SWIFT_ICON'
import Cocoa

let srcPath = CommandLine.arguments[1]
let outDir = CommandLine.arguments[2]
let cs = CGColorSpaceCreateDeviceRGB()

guard let srcImg = NSImage(contentsOfFile: srcPath),
      let cgSrc = srcImg.cgImage(forProposedRect: nil, context: nil, hints: nil) else {
    fputs("Error: Failed to load \(srcPath)\n", stderr)
    exit(1)
}

func renderAt(_ src: CGImage, px: Int) -> CGImage {
    var cur = src
    while cur.width > px * 2 {
        let next = max(px, cur.width / 2)
        let c = CGContext(data: nil, width: next, height: next, bitsPerComponent: 8, bytesPerRow: next * 4, space: cs, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
        c.interpolationQuality = .high
        c.draw(cur, in: CGRect(x: 0, y: 0, width: next, height: next))
        cur = c.makeImage()!
    }
    let finalCtx = CGContext(data: nil, width: px, height: px, bitsPerComponent: 8, bytesPerRow: px * 4, space: cs, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    finalCtx.interpolationQuality = .high
    finalCtx.draw(cur, in: CGRect(x: 0, y: 0, width: px, height: px))
    return finalCtx.makeImage()!
}

let specs: [(Int, String)] = [
    (16, "icon_16x16.png"), (32, "icon_16x16@2x.png"),
    (32, "icon_32x32.png"), (64, "icon_32x32@2x.png"),
    (128, "icon_128x128.png"), (256, "icon_128x128@2x.png"),
    (256, "icon_256x256.png"), (512, "icon_256x256@2x.png"),
    (512, "icon_512x512.png"), (1024, "icon_512x512@2x.png")
]
for (px, name) in specs {
    let img = renderAt(cgSrc, px: px)
    let rep = NSBitmapImageRep(cgImage: img)
    if let png = rep.representation(using: .png, properties: [:]) {
        try? png.write(to: URL(fileURLWithPath: outDir).appendingPathComponent(name))
    }
}
SWIFT_ICON
    iconutil -c icns "$ICONSET_DIR" -o "$APP_BUNDLE/Contents/Resources/AppIcon.icns"
    rm -rf "$ICONSET_DIR"
fi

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

# Sign universal bundle (use fixed self-signed identity when provided, else ad-hoc fallback)
MACOS_SIGN_IDENTITY="${MACOS_SIGN_IDENTITY:-}"
MACOS_SIGN_KEYCHAIN="${MACOS_SIGN_KEYCHAIN:-}"

if [ -n "$MACOS_SIGN_IDENTITY" ]; then
  echo "Signing CatCursor.app with fixed identity: $MACOS_SIGN_IDENTITY"
  KEYCHAIN_ARGS=()
  if [ -n "$MACOS_SIGN_KEYCHAIN" ]; then
    KEYCHAIN_ARGS=(--keychain "$MACOS_SIGN_KEYCHAIN")
  fi
  codesign --force --deep --sign "$MACOS_SIGN_IDENTITY" \
    ${KEYCHAIN_ARGS[@]+"${KEYCHAIN_ARGS[@]}"} \
    --requirements "=designated => identifier \"com.duye0120.catcursor\" and certificate leaf[subject.CN] = \"${MACOS_SIGN_IDENTITY}\"" \
    "$APP_BUNDLE"
  codesign --verify --deep --strict "$APP_BUNDLE"
  codesign -dr - "$APP_BUNDLE"
else
  echo "MACOS_SIGN_IDENTITY not set; falling back to ad-hoc signing."
  codesign --force --deep --sign - "$APP_BUNDLE"
fi

# Create .zip archive (ditto preserves macOS bundle metadata & signatures)
ZIP_OUT="$DIST_DIR/CatCursor-v${VERSION}-macos-universal.zip"
ditto -c -k --sequesterRsrc --keepParent "$APP_BUNDLE" "$ZIP_OUT"
shasum -a 256 "$ZIP_OUT" | awk '{print $1}' > "${ZIP_OUT}.sha256"

# Create drag-to-Applications .dmg
DMG_STAGE="$DIST_DIR/dmg-stage"
mkdir -p "$DMG_STAGE"
cp -R "$APP_BUNDLE" "$DMG_STAGE/"
ln -s /Applications "$DMG_STAGE/Applications"
cat > "$DMG_STAGE/首次打开必看.txt" <<'README_EOF'
CatCursor macOS 首次打开必看
============================

步骤 1：把 CatCursor.app 拖进旁边的 Applications（应用程序）文件夹。

步骤 2：由于本工具免费开源、未购买 Apple 开发者证书，首次打开若提示「已损坏，无法打开」，请打开「终端」粘贴运行下面这行命令：

    xattr -cr /Applications/CatCursor.app

回车后重新双击打开即可正常使用。

------------------------------------------------------------
更推荐：一行命令自动安装 / 覆盖升级（免拦截）
------------------------------------------------------------
在「终端」粘贴运行：

    curl -fsSL https://raw.githubusercontent.com/Duye0120/cat-cursor/main/install-macos.sh | bash

提示：升级新版后若打字拍爪不生效，请到「系统设置 → 隐私与安全性 → 辅助功能 / 输入监控」中移除旧条目并重新勾选 CatCursor。
README_EOF
DMG_OUT="$DIST_DIR/CatCursor-v${VERSION}-macos-universal.dmg"
hdiutil create -volname "CatCursor v${VERSION}" -srcfolder "$DMG_STAGE" -ov -format UDZO "$DMG_OUT"
rm -rf "$DMG_STAGE"

echo "Built macOS artifacts:"
ls -lh "$ZIP_OUT" "${ZIP_OUT}.sha256" "$DMG_OUT"
