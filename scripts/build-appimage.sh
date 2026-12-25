#!/usr/bin/env bash
# Build a self-contained x86_64 Accessory Manager AppImage.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

ARCH="${ARCH:-x86_64}"
DIST="$ROOT/dist"
APPDIR="$ROOT/AppDir"
BIN_NAME="accessory-manager"
VERSION="$(grep -m1 '^version' Cargo.toml | cut -d '"' -f2)"
OUT="$DIST/Accessory_Manager-${VERSION}-${ARCH}.AppImage"

mkdir -p "$DIST"

echo "==> Running tests"
if [[ -f Cargo.lock ]]; then
  cargo test --locked --all-targets
else
  cargo test --all-targets
fi

echo "==> Building release binary"
if [[ -f Cargo.lock ]]; then
  cargo build --release --locked
else
  cargo build --release
fi

echo "==> Preparing AppDir"
rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin" \
         "$APPDIR/usr/share/applications" \
         "$APPDIR/usr/share/icons/hicolor/256x256/apps" \
         "$APPDIR/usr/share/metainfo"

install -m 0755 "$ROOT/target/release/$BIN_NAME" "$APPDIR/usr/bin/$BIN_NAME"
install -m 0644 "$ROOT/packaging/accessory-manager.desktop" "$APPDIR/usr/share/applications/"
install -m 0644 "$ROOT/packaging/accessory-manager.desktop" "$APPDIR/accessory-manager.desktop"
install -m 0644 "$ROOT/packaging/accessory-manager.png" "$APPDIR/accessory-manager.png"
install -m 0644 "$ROOT/packaging/accessory-manager.png" "$APPDIR/usr/share/icons/hicolor/256x256/apps/accessory-manager.png"
install -m 0644 "$ROOT/packaging/accessory-manager.svg" "$APPDIR/usr/share/icons/hicolor/scalable/apps/accessory-manager.svg" 2>/dev/null || {
  mkdir -p "$APPDIR/usr/share/icons/hicolor/scalable/apps"
  install -m 0644 "$ROOT/packaging/accessory-manager.svg" "$APPDIR/usr/share/icons/hicolor/scalable/apps/accessory-manager.svg"
}
install -m 0755 "$ROOT/packaging/AppRun" "$APPDIR/AppRun"

LINUXDEPLOY="${LINUXDEPLOY:-$DIST/linuxdeploy-${ARCH}.AppImage}"
if [[ ! -x "$LINUXDEPLOY" ]]; then
  echo "==> Downloading linuxdeploy"
  curl -fsSL -o "$LINUXDEPLOY" \
    "https://github.com/linuxdeploy/linuxdeploy/releases/download/continuous/linuxdeploy-${ARCH}.AppImage"
  chmod +x "$LINUXDEPLOY"
fi

export APPIMAGE_EXTRACT_AND_RUN=1
export LDAI_OUTPUT="$OUT"
export LINUXDEPLOY_OUTPUT_VERSION="$VERSION"

echo "==> Bundling libraries and writing AppImage"
"$LINUXDEPLOY" \
  --appdir "$APPDIR" \
  --executable "$APPDIR/usr/bin/$BIN_NAME" \
  --desktop-file "$APPDIR/accessory-manager.desktop" \
  --icon-file "$APPDIR/accessory-manager.png" \
  --output appimage

# linuxdeploy writes the AppImage into the working directory by default.
if [[ ! -f "$OUT" ]]; then
  found="$(ls -1 ./*.AppImage 2>/dev/null | head -n1 || true)"
  if [[ -n "$found" ]]; then
    mv "$found" "$OUT"
  fi
fi

if [[ ! -f "$OUT" ]]; then
  echo "AppImage was not produced" >&2
  exit 1
fi

chmod +x "$OUT"
echo "==> Built $OUT"
ls -lh "$OUT"
