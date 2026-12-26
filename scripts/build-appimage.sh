#!/usr/bin/env bash
# Build a self-contained x86_64 Accessory Manager AppImage.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

ARCH="${ARCH:-x86_64}"
DIST="$ROOT/dist"
APPDIR="$ROOT/AppDir"
TOOLS="$DIST/tools"
BIN_NAME="accessory-manager"
VERSION="$(grep -m1 '^version' Cargo.toml | cut -d '"' -f2)"
OUT="$DIST/Accessory_Manager-${VERSION}-${ARCH}.AppImage"

mkdir -p "$DIST" "$TOOLS"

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
         "$APPDIR/usr/lib" \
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

download_tool() {
  local dest="$1"
  local url="$2"
  if [[ ! -x "$dest" ]]; then
    echo "==> Downloading $(basename "$dest")"
    curl -fsSL -o "$dest" "$url"
    chmod +x "$dest"
  fi
}

LINUXDEPLOY="${LINUXDEPLOY:-$TOOLS/linuxdeploy-${ARCH}.AppImage}"
APPIMAGETOOL="${APPIMAGETOOL:-$TOOLS/appimagetool-${ARCH}.AppImage}"
download_tool "$LINUXDEPLOY" \
  "https://github.com/linuxdeploy/linuxdeploy/releases/download/continuous/linuxdeploy-${ARCH}.AppImage"
download_tool "$APPIMAGETOOL" \
  "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-${ARCH}.AppImage"

export APPIMAGE_EXTRACT_AND_RUN=1
export LINUXDEPLOY_OUTPUT_VERSION="$VERSION"

echo "==> Bundling libraries into AppDir"
"$LINUXDEPLOY" \
  --appdir "$APPDIR" \
  --executable "$APPDIR/usr/bin/$BIN_NAME" \
  --desktop-file "$APPDIR/accessory-manager.desktop" \
  --icon-file "$APPDIR/accessory-manager.png"

# Host base libraries must not ship inside the AppImage. Bundling Ubuntu's older
# GLib makes the binary's RUNPATH load it ahead of the host, which then breaks
# newer distro libgio/libappindicator (Fedora 44: undefined symbol
# g_hash_table_get_values_as_ptr_array). Strip the AppImage excludelist plus the
# full GLib family before writing the final image.
echo "==> Removing host system libraries from AppDir"
strip_host_libraries() {
  local dir="$1"
  [[ -d "$dir" ]] || return 0

  local patterns=(
    # GLib / GObject / GIO — must match the host, never mix versions
    'libglib-2.0.so*'
    'libgobject-2.0.so*'
    'libgio-2.0.so*'
    'libgmodule-2.0.so*'
    'libgthread-2.0.so*'
    'libgirepository-1.0.so*'
    # glibc
    'ld-linux*.so*'
    'ld-linux-x86-64.so*'
    'libc.so*'
    'libm.so*'
    'libdl.so*'
    'libpthread.so*'
    'librt.so*'
    'libresolv.so*'
    'libutil.so*'
    'libanl.so*'
    'libnsl.so*'
    'libBrokenLocale.so*'
    'libthread_db.so*'
    'libmvec.so*'
    'libnss_*.so*'
    'libstdc++.so*'
    'libgcc_s.so*'
    # GL / Mesa / DRM
    'libGL.so*'
    'libEGL.so*'
    'libGLdispatch.so*'
    'libGLX.so*'
    'libOpenGL.so*'
    'libglapi.so*'
    'libgbm.so*'
    'libdrm.so*'
    # X11 / XCB / Wayland
    'libX11.so*'
    'libX11-xcb.so*'
    'libxcb.so*'
    'libxcb-*.so*'
    'libXext.so*'
    'libXrender.so*'
    'libXi.so*'
    'libXcursor.so*'
    'libXrandr.so*'
    'libXinerama.so*'
    'libXfixes.so*'
    'libXdamage.so*'
    'libXcomposite.so*'
    'libXau.so*'
    'libXdmcp.so*'
    'libwayland-client.so*'
    'libwayland-server.so*'
    'libwayland-cursor.so*'
    'libwayland-egl.so*'
    'libxkbcommon.so*'
    'libxkbcommon-x11.so*'
    # Other AppImage excludelist entries commonly pulled in as deps
    'libasound.so*'
    'libfontconfig.so*'
    'libfreetype.so*'
    'libharfbuzz.so*'
    'libcom_err.so*'
    'libexpat.so*'
    'libgpg-error.so*'
    'libICE.so*'
    'libSM.so*'
    'libusb-1.0.so*'
    'libuuid.so*'
    'libz.so*'
    'libjack.so*'
    'libpipewire-0.3.so*'
    'libfribidi.so*'
    'libgmp.so*'
  )

  local pattern
  for pattern in "${patterns[@]}"; do
    find "$dir" -maxdepth 2 \( -type f -o -type l \) -name "$pattern" -print -delete
  done
}

strip_host_libraries "$APPDIR/usr/lib"
strip_host_libraries "$APPDIR/usr/lib64"
strip_host_libraries "$APPDIR/usr/lib/${ARCH}-linux-gnu"

echo "==> Verifying GLib is not bundled"
if find "$APPDIR" \( -name 'libglib-2.0.so*' -o -name 'libgobject-2.0.so*' -o -name 'libgio-2.0.so*' -o -name 'libgmodule-2.0.so*' -o -name 'libgthread-2.0.so*' \) | grep -q .; then
  echo "GLib family libraries are still present in AppDir:" >&2
  find "$APPDIR" \( -name 'libglib-2.0.so*' -o -name 'libgobject-2.0.so*' -o -name 'libgio-2.0.so*' \) >&2
  exit 1
fi

echo "==> Remaining bundled libraries"
find "$APPDIR/usr/lib" -maxdepth 2 \( -type f -o -type l \) | sort || true

echo "==> Writing AppImage"
ARCH="$ARCH" "$APPIMAGETOOL" "$APPDIR" "$OUT"

if [[ ! -f "$OUT" ]]; then
  echo "AppImage was not produced" >&2
  exit 1
fi

chmod +x "$OUT"
echo "==> Built $OUT"
ls -lh "$OUT"
