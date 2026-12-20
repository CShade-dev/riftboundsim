#!/bin/bash
# The Mac app: Riftbound.app for Apple silicon and Intel Macs in one, zipped for download.
#
#   tools/build_mac.sh        ->  build/mac/Riftbound.app and build/mac/Riftbound-Mac.zip
#
# Needs a Mac with Xcode's command line tools and rustup. Settings, as for ios/build.sh:
#   RB_BUILD=42                         the build number (default: the date and time)
#   RB_CONTENT_URL=https://.../manifest.json   where the app checks for new cards, puzzles and decks
#
# It isn't signed with an Apple Developer ID (only "ad hoc", which Apple silicon needs to run it), so
# the first time macOS asks: open it once, then System Settings > Privacy & Security > Open Anyway.
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION="${RB_VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' crates/desktop/Cargo.toml | head -1)}"
export RB_BUILD="${RB_BUILD:-$(date -u +%y%m%d%H%M)}"
export RB_BUILD_TIME="${RB_BUILD_TIME:-$(date -u +%s)}"
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-11.0}"
echo "Riftbound $VERSION (build $RB_BUILD) for Mac${RB_CONTENT_URL:+, live content from $RB_CONTENT_URL}"

OUT=build/mac
APP="$OUT/Riftbound.app"
rm -rf "$OUT"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

# one program for both kinds of Mac
for t in aarch64-apple-darwin x86_64-apple-darwin; do
  rustup target add "$t" >/dev/null
  cargo build --release -p riftbound --bin riftbound --target "$t"
done
lipo -create -output "$APP/Contents/MacOS/riftbound" \
  target/aarch64-apple-darwin/release/riftbound target/x86_64-apple-darwin/release/riftbound

# the icon, at every size the Finder and the Dock ask for
SET="$OUT/AppIcon.iconset"
mkdir -p "$SET"
for s in 16 32 128 256 512; do
  sips -z "$s" "$s" crates/desktop/assets/icon-mac.png --out "$SET/icon_${s}x${s}.png" >/dev/null
  sips -z $((s * 2)) $((s * 2)) crates/desktop/assets/icon-mac.png --out "$SET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$SET" -o "$APP/Contents/Resources/AppIcon.icns"
rm -rf "$SET"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleDisplayName</key><string>Riftbound Practice</string>
  <key>CFBundleExecutable</key><string>riftbound</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundleIdentifier</key><string>com.calebshade.riftboundpractice.mac</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>Riftbound</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$RB_BUILD</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.card-games</string>
  <key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSHumanReadableCopyright</key><string>Unofficial fan project, not made or endorsed by Riot Games.</string>
</dict>
</plist>
PLIST
plutil -lint "$APP/Contents/Info.plist" >/dev/null

codesign --force --deep --sign - "$APP"
ditto -c -k --keepParent "$APP" "$OUT/Riftbound-Mac.zip"
echo "Made $OUT/Riftbound-Mac.zip"
