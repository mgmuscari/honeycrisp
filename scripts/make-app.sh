#!/bin/sh
# Build "Honeycrisp.app": the launcher, the emulator and the web relay in one bundle.
# Usage: scripts/make-app.sh [destination dir, default: ~/Applications]
set -e
cd "$(dirname "$0")/.."
cargo build --release
DEST="${1:-$HOME/Applications}"
APP="$DEST/Honeycrisp.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS"
cp target/release/honeycrisp-launcher target/release/honeycrisp target/release/honeycrisp-relay "$APP/Contents/MacOS/"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Honeycrisp</string>
  <key>CFBundleDisplayName</key><string>Honeycrisp</string>
  <key>CFBundleIdentifier</key><string>social.ontologi.honeycrisp</string>
  <key>CFBundleExecutable</key><string>honeycrisp-launcher</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
echo "built $APP"
