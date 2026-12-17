#!/bin/bash
# Build the iPhone app on a Mac: the Rust code as a static library, then the Xcode project around
# it, then open it in Xcode. Pick your Apple ID under Signing & Capabilities, plug in your iPhone
# and press Run.
#
#   ./ios/build.sh           for an iPhone
#   ./ios/build.sh sim       also for the iOS Simulator (Apple silicon Macs)
#   ./ios/build.sh ipa       an unsigned ios/build/Riftbound.ipa for SideStore, AltStore and other
#                            sideloaders (they sign it with your Apple ID); GitHub Actions runs this
#
#   RB_CONTENT_URL=https://…/content/manifest.json   where the app looks for live content updates
#                            (else ios/content-url.txt, if there is one)
#   RB_BUILD=42              the build number (default: the date and time)
#
#   RB_TEAM=ABCDE12345 ./ios/build.sh          sign with this team without picking it in Xcode
#   RB_BUNDLE_ID=com.you.riftbound ./ios/build.sh   another app ID (each Apple ID needs its own)
set -euo pipefail
IOS="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$IOS/.." && pwd)"

say() { printf '\n\033[1m%s\033[0m\n' "$*"; }

# ---- tools
if ! xcode-select -p >/dev/null 2>&1 || ! command -v xcodebuild >/dev/null; then
  echo "Xcode isn't set up. Install it from the App Store, open it once to finish installing, then run this again."; exit 1
fi
if ! command -v cargo >/dev/null; then
  [ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
fi
if ! command -v cargo >/dev/null; then
  echo "Rust isn't installed. Install it with:"
  echo "  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
  echo "then open a new Terminal window and run this again."; exit 1
fi
if ! command -v xcodegen >/dev/null; then
  if command -v brew >/dev/null; then say "Installing XcodeGen"; brew install xcodegen
  else echo "XcodeGen is needed: install Homebrew (https://brew.sh), then: brew install xcodegen"; exit 1; fi
fi

export IPHONEOS_DEPLOYMENT_TARGET=16.0
cd "$ROOT"

# ---- what the build carries: its version and number, when it was made (live content published
# before this is already in the app), and where live content comes from
export RB_VERSION="${RB_VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' crates/desktop/Cargo.toml | head -1)}"
export RB_BUILD="${RB_BUILD:-$(date -u +%y%m%d%H%M)}"
export RB_BUILD_TIME="${RB_BUILD_TIME:-$(date -u +%s)}"
if [ -z "${RB_CONTENT_URL:-}" ] && [ -f "$IOS/content-url.txt" ]; then export RB_CONTENT_URL="$(tr -d ' \n\r' < "$IOS/content-url.txt")"; fi
say "Riftbound $RB_VERSION (build $RB_BUILD)${RB_CONTENT_URL:+, live content from $RB_CONTENT_URL}"

# ---- the Rust library
build() { # target, folder
  say "Building the app for $1 (the first build takes a few minutes)"
  rustup target add "$1" >/dev/null
  cargo rustc -p riftbound --lib --release --target "$1" --crate-type staticlib
  mkdir -p "$IOS/build/$2"
  cp "target/$1/release/librbapp.a" "$IOS/build/$2/librbapp.a"
}
build aarch64-apple-ios device
if [ "${1:-}" = sim ]; then build aarch64-apple-ios-sim sim; fi

# ---- the Xcode project
say "Making the Xcode project"
cd "$IOS"
export RB_BUNDLE_ID="${RB_BUNDLE_ID:-com.calebshade.riftboundpractice}"
export RB_TEAM="${RB_TEAM:-}"
xcodegen generate --spec project.yml --quiet

if [ "${1:-}" = ipa ]; then
  # unsigned: a sideloader signs it with your Apple ID as it installs it
  say "Building Riftbound.ipa"
  rm -rf build/xc build/ipa build/Riftbound.ipa
  xcodebuild -project Riftbound.xcodeproj -target Riftbound -configuration Release -sdk iphoneos \
    SYMROOT="$IOS/build/xc" CODE_SIGNING_ALLOWED=NO CODE_SIGNING_REQUIRED=NO CODE_SIGN_IDENTITY="" -quiet build
  mkdir -p build/ipa/Payload
  cp -R build/xc/Release-iphoneos/Riftbound.app build/ipa/Payload/
  (cd build/ipa && zip -qry ../Riftbound.ipa Payload)
  say "Made ios/build/Riftbound.ipa ($(du -h build/Riftbound.ipa | cut -f1))"
  exit 0
fi
say "Opening Xcode. Choose your team under Signing & Capabilities, pick your iPhone at the top, press Run."
open Riftbound.xcodeproj
