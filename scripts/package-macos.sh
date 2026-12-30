#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=13.0
export RUSTFLAGS="--remap-path-prefix=$HOME=/builder -C strip=debuginfo"
version=$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -1)
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
for arch in aarch64 x86_64; do
  cargo build --release --locked --target "$arch-apple-darwin"
done

mkdir -p target/macos
tmp=$(mktemp -d "$PWD/target/macos/stage.XXXXXXXX")
app="$tmp/image/AI Plan Monitor.app"
exe="$app/Contents/MacOS/ai-plan-monitor"
res="$app/Contents/Resources"
mkdir -p "$app/Contents/MacOS" "$res" "$tmp/monitor.iconset"
lipo -create target/{aarch64,x86_64}-apple-darwin/release/ai-plan-monitor -output "$exe"
chmod 755 "$exe"
lipo -verify_arch arm64 x86_64 "$exe"
lipo -info "$exe"
otool -L "$exe"
cp LICENSE THIRD-PARTY-NOTICES.txt "$res/"

# Render the repository vector icon using the macOS image framework.
swift - assets/monitor.svg "$tmp/monitor.iconset" <<'SWIFT'
import AppKit
let input = NSImage(contentsOfFile: CommandLine.arguments[1])!
for size in [16,32,128,256,512] {
    for scale in [1,2] {
        let n = size * scale
        let rep = NSBitmapImageRep(bitmapDataPlanes:nil, pixelsWide:n, pixelsHigh:n,
          bitsPerSample:8, samplesPerPixel:4, hasAlpha:true, isPlanar:false,
          colorSpaceName:.deviceRGB, bytesPerRow:0, bitsPerPixel:0)!
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep:rep)!
        input.draw(in:NSRect(x:0,y:0,width:CGFloat(n),height:CGFloat(n)))
        NSGraphicsContext.restoreGraphicsState()
        let name = "icon_\(size)x\(size)" + (scale == 2 ? "@2x" : "") + ".png"
        try rep.representation(using:.png,properties:[:])!.write(to: URL(fileURLWithPath: CommandLine.arguments[2]).appendingPathComponent(name))
    }
}
SWIFT
iconutil -c icns "$tmp/monitor.iconset" -o "$res/monitor.icns"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>io.github.wanrenjie.AIPlanMonitor</string>
<key>CFBundleExecutable</key><string>ai-plan-monitor</string>
<key>CFBundleName</key><string>AI Plan Monitor</string>
<key>CFBundleIconFile</key><string>monitor.icns</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>$version</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - --timestamp=none "$app"
codesign --verify --deep --strict --verbose=2 "$app"
ln -s /Applications "$tmp/image/Applications"
dmg="$PWD/target/macos/AIPlanMonitor-macOS-universal.dmg"
hdiutil create -ov -fs HFS+ -volname "AI Plan Monitor" -srcfolder "$tmp/image" -format UDZO "$dmg"
hdiutil verify "$dmg"
shasum -a 256 "$dmg"
