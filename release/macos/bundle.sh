#!/usr/bin/env bash
# Build the macOS app bundle and disk image.
#
# macOS reads the Dock/Finder icon from the bundle (Contents/Resources/
# AppIcon.icns); CPUI's Options::icon only covers the Windows/Linux taskbar.
# The iconset PNGs come from `cargo xtask icons`, which renders them from
# assets/icon.svg.
#
# Usage:
#   release/macos/bundle.sh [--target <triple>] [--sign <identity|adhoc>] [--locked]
#
#   --target  Rust target triple to build (default: this machine's host)
#   --sign    Signing identity; `adhoc` signs without a certificate
#             (default: "InputDoze Dev" when the login keychain has it,
#             otherwise ad-hoc)
#   --locked  Build with --locked, for CI where the lock file is authoritative
#
# Output: target/InputDoze.app and target/InputDoze-<version>-<arch>.dmg
set -euo pipefail

usage() {
    sed -n '3,18p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
}

TARGET=""
SIGN=""
CARGO_LOCKED=""
while [ $# -gt 0 ]; do
    case "$1" in
        --target) TARGET="${2:?--target needs a triple}"; shift 2 ;;
        --sign) SIGN="${2:?--sign needs a value}"; shift 2 ;;
        --locked) CARGO_LOCKED="--locked"; shift ;;
        -h|--help) usage; exit 0 ;;
        *) echo "unknown argument: $1" >&2; usage >&2; exit 2 ;;
    esac
done

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

BUNDLE_ID="cn.imlete.apps.inputdoze"
APP_NAME="InputDoze"
EXE="inputdoze"

VERSION="$(awk '/^\[workspace.package\]/{flag=1} flag && /^version = /{v=$3; gsub(/[" ,]/,"",v); print v; exit}' Cargo.toml)"
[ -n "$VERSION" ] || { echo "could not read the workspace version" >&2; exit 1; }

HOST="$(rustc -vV | awk '/^host:/{print $2}')"
[ -n "$TARGET" ] || TARGET="$HOST"
case "$TARGET" in
    aarch64-apple-darwin) ARCH="arm64" ;;
    x86_64-apple-darwin) ARCH="x64" ;;
    *) echo "unsupported macOS target: $TARGET" >&2; exit 2 ;;
esac

echo "building $APP_NAME $VERSION for $TARGET"
cargo build --release --target "$TARGET" ${CARGO_LOCKED:+"$CARGO_LOCKED"}

APP="$ROOT/target/$APP_NAME.app"
DMG="$ROOT/target/$APP_NAME-$VERSION-$ARCH.dmg"
rm -rf "$APP" "$DMG"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

cp "$ROOT/target/$TARGET/release/$EXE" "$APP/Contents/MacOS/$EXE"
iconutil -c icns "$ROOT/assets/icon.iconset" -o "$APP/Contents/Resources/AppIcon.icns"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>${APP_NAME}</string>
    <key>CFBundleDisplayName</key>
    <string>${APP_NAME}</string>
    <key>CFBundleIdentifier</key>
    <string>${BUNDLE_ID}</string>
    <key>CFBundleExecutable</key>
    <string>${EXE}</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>${VERSION}</string>
    <key>CFBundleVersion</key>
    <string>${VERSION}</string>
    <key>LSMinimumSystemVersion</key>
    <string>11.0</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.productivity</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
PLIST

# TCC only applies a grant to an app whose signature is valid; a bundle with an
# unbound Info.plist and unsealed resources gets the switch in System Settings
# yet receives no events.
#
# Ad-hoc signatures key TCC to the cdhash, so every rebuild invalidates the
# grant. When a self-signed "InputDoze Dev" identity exists in the login
# keychain, sign with it instead: the designated requirement then pins the
# certificate, and the grant survives rebuilds.
if [ -z "$SIGN" ]; then
    if security find-identity -p codesigning 2>/dev/null | grep -q '"InputDoze Dev"'; then
        SIGN="InputDoze Dev"
    else
        SIGN="adhoc"
    fi
fi
if [ "$SIGN" = "adhoc" ]; then
    codesign --force --sign - --identifier "$BUNDLE_ID" "$APP"
else
    codesign --force --sign "$SIGN" --identifier "$BUNDLE_ID" "$APP" \
        || { echo "signing with '$SIGN' failed; falling back to ad-hoc" >&2
             codesign --force --sign - --identifier "$BUNDLE_ID" "$APP"; }
fi
codesign --verify --verbose=2 "$APP"

# Mount, then drag InputDoze onto the Applications shortcut. `ditto` copies the
# bundle with its signature intact, and the symlink gives the usual layout.
STAGE="$ROOT/target/dmg-stage"
rm -rf "$STAGE"
mkdir -p "$STAGE"
ditto "$APP" "$STAGE/$APP_NAME.app"
ln -s /Applications "$STAGE/Applications"
hdiutil create -quiet -volname "$APP_NAME" -srcfolder "$STAGE" -ov -format UDZO "$DMG"
rm -rf "$STAGE"

echo "built $APP"
echo "built $DMG"
