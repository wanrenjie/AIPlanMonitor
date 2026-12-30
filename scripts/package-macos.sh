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
lipo "$exe" -verify_arch arm64 x86_64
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
<key>LSUIElement</key><true/>
</dict></plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - --timestamp=none "$app"
codesign --verify --deep --strict --verbose=2 "$app"
ln -s /Applications "$tmp/image/Applications"
dmg="$PWD/target/macos/AIPlanMonitor-macOS-universal.dmg"
hdiutil create -ov -fs HFS+ -volname "AI Plan Monitor" -srcfolder "$tmp/image" -format UDZO "$dmg"
hdiutil verify "$dmg"
if [[ "${GITHUB_ACTIONS:-}" == true ]]; then
  # Start the actual mounted bundle with a clean profile. The web UI sends
  # Ready via IPC before the first sync can create and populate the database.
  mkdir -p "$tmp/mount" "$tmp/home" "$tmp/data"
  hdiutil attach -nobrowse -readonly -mountpoint "$tmp/mount" "$dmg"
  mounted="$tmp/mount/AI Plan Monitor.app"
  codesign --verify --deep --strict "$mounted"
  python3 - "$mounted" <<'PY'
from pathlib import Path
import re, sys
root = Path(sys.argv[1])
files = {p.relative_to(root).as_posix() for p in root.rglob("*") if p.is_file()}
assert files == {
    "Contents/Info.plist", "Contents/MacOS/ai-plan-monitor",
    "Contents/Resources/monitor.icns", "Contents/Resources/LICENSE",
    "Contents/Resources/THIRD-PARTY-NOTICES.txt", "Contents/_CodeSignature/CodeResources",
}, "Unexpected app bundle contents"
for name in files:
    data = (root/name).read_bytes()
    assert not re.search(rb"(?:sk-[A-Za-z0-9_-]{20,}|AIza[\w-]{32,}|xai-[\w-]{20,}|(?:gh[pours]_|github_pat_)[\w-]{25,}|-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----)", data), name
print("Bundle contents and credential pattern checks passed")
PY
  HOME="$tmp/home" AIPM_DATA_DIR="$tmp/data" "$mounted/Contents/MacOS/ai-plan-monitor" &
  pid=$!
  trap 'kill "$pid" 2>/dev/null || true; wait "$pid" || true; hdiutil detach "$tmp/mount"' EXIT
  for i in {1..45}; do
    kill -0 "$pid"
    if [[ -s "$tmp/data/monitor.db" ]] && [[ "$(sqlite3 -readonly "$tmp/data/monitor.db" 'SELECT COUNT(*) FROM sync_runs;' 2>/dev/null || true)" -gt 0 ]]; then
      echo "Mounted app completed its first sync on $(uname -m)"
      break
    fi
    sleep 1
  done
  [[ ! -f "$tmp/data/startup-error.txt" ]]
  [[ "$(sqlite3 -readonly "$tmp/data/monitor.db" 'SELECT COUNT(*) FROM sync_runs;')" -gt 0 ]]
fi
shasum -a 256 "$dmg"
