#!/bin/bash
# Builds "Chromalens GC-MS.app" for macOS (Apple Silicon or Intel, whichever this Mac is).
# Run it on a Mac with Rust installed (https://rustup.rs) and Xcode command line tools:
#   bash packaging/macos/build_mac_app.sh
# The result is written to dist/Chromalens GC-MS.app
set -euo pipefail

cd "$(dirname "$0")/../.."
APP="dist/Chromalens GC-MS.app"
WORK="build/macos"

cargo build --release

rm -rf "$APP" "$WORK"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$WORK/AppIcon.iconset"
cp target/release/chromalens-gcms "$APP/Contents/MacOS/chromalens-gcms"
cp packaging/macos/Info.plist "$APP/Contents/Info.plist"

# App icon: draw the 1024 px logo with the program itself, then make an .icns file.
cargo run --release -- --write-icon "$WORK/logo-1024.png" 1024
for size in 16 32 128 256 512; do
  sips -z "$size" "$size" "$WORK/logo-1024.png" --out "$WORK/AppIcon.iconset/icon_${size}x${size}.png" >/dev/null
  sips -z "$((size * 2))" "$((size * 2))" "$WORK/logo-1024.png" --out "$WORK/AppIcon.iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$WORK/AppIcon.iconset" -o "$APP/Contents/Resources/AppIcon.icns"

# ThermoRawFileParser converts Orbitrap .raw files. Put the official Mac build for each chip
# in the app: osx-arm64 (Apple Silicon) and osx (Intel).
PARSER="$APP/Contents/MacOS/ThermoRawFileParser"
BASE="https://github.com/CompOmics/ThermoRawFileParser/releases/download/v.2.0.0-dev"
for chip in osx-arm64 osx; do
  mkdir -p "$PARSER/$chip" "$WORK/trfp-$chip"
  curl -fL --retry 3 -o "$WORK/trfp-$chip.zip" "$BASE/ThermoRawFileParser-v.2.0.0-dev-$chip.zip"
  unzip -q "$WORK/trfp-$chip.zip" -d "$WORK/trfp-$chip"
  exe=$(find "$WORK/trfp-$chip" -type f -name ThermoRawFileParser | head -n 1)
  if [ -z "$exe" ]; then
    echo "ThermoRawFileParser ($chip) was not found in its zip. The app would not convert RAW files." >&2
    exit 1
  fi
  cp -R "$(dirname "$exe")/." "$PARSER/$chip/"
  chmod +x "$PARSER/$chip/ThermoRawFileParser"
done

echo "Done: $APP"
echo "To share it, zip the .app (for example: ditto -c -k --keepParent \"$APP\" dist/Chromalens-GC-MS-mac.zip)."
