#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

SKIP_BUILD=false
for arg in "$@"; do
  case "$arg" in
    --skip-build) SKIP_BUILD=true ;;
    *)
      echo "Unknown option: $arg" >&2
      exit 1
      ;;
  esac
done

VERSION="$(awk -F'"' '/^version = /{print $2; exit}' Cargo.toml)"
VERSION="${VERSION:-2.0.0}"

if [[ "$SKIP_BUILD" != "true" ]]; then
  cargo build --release
fi

BIN_PATH="target/release/InvoiceGenerator"
if [[ ! -f "$BIN_PATH" ]]; then
  echo "Error: $BIN_PATH not found. Run without --skip-build first." >&2
  exit 1
fi

TYPST_SRC=""
if [[ -f "bin/typst" ]]; then
  TYPST_SRC="bin/typst"
elif command -v typst >/dev/null 2>&1; then
  TYPST_SRC="$(command -v typst)"
else
  echo "Error: typst binary not found in bin/typst or PATH." >&2
  exit 1
fi

APP_DIR="dist/Invoice Generator.app"
DMG_STAGE="dist/dmg"
ARCH="$(uname -m)"
DMG_OUT="dist/InvoiceGenerator-macos-${ARCH}.dmg"

rm -rf dist
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources/bin" "$DMG_STAGE"

cp "$BIN_PATH" "$APP_DIR/Contents/MacOS/InvoiceGenerator"
chmod 755 "$APP_DIR/Contents/MacOS/InvoiceGenerator"
cp "assets/icons/icon.icns" "$APP_DIR/Contents/Resources/icon.icns"
cp "$TYPST_SRC" "$APP_DIR/Contents/Resources/bin/typst"
chmod 755 "$APP_DIR/Contents/Resources/bin/typst"

cat > "$APP_DIR/Contents/Info.plist" << EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>Invoice Generator</string>
  <key>CFBundleDisplayName</key>
  <string>Invoice Generator</string>
  <key>CFBundleIdentifier</key>
  <string>com.invoice.generator</string>
  <key>CFBundleVersion</key>
  <string>${VERSION}</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundleExecutable</key>
  <string>InvoiceGenerator</string>
  <key>CFBundleIconFile</key>
  <string>icon.icns</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
EOF

codesign --force --deep --sign - "$APP_DIR"

cp -R "$APP_DIR" "$DMG_STAGE/"
ln -s /Applications "$DMG_STAGE/Applications"

hdiutil create \
  -volname "Invoice Generator" \
  -srcfolder "$DMG_STAGE" \
  -ov -format UDZO \
  "$DMG_OUT"

ls -lh "$DMG_OUT"
echo "Created DMG: $ROOT_DIR/$DMG_OUT"
