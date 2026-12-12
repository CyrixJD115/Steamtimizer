#!/usr/bin/env bash
# Package the Linux build as an AppImage: one file that runs on any desktop distro, Steam Deck included.
#
# Usage: app/packaging/make-appimage.sh [output-dir]      (default: dist/)
#   Builds the release binary (unless STEAMTIMIZER_BIN points at one), assembles an AppDir and runs appimagetool.
#   Output: <output-dir>/Steamtimizer-<version>-x86_64.AppImage and its .zsync (for AppImageUpdate).
#
# Steamtimizer's launcher calls the AppImage file itself ($APPIMAGE), so a game's launch options keep working across starts;
# keep the AppImage where it is once a game uses the launcher (moving it means clicking "Add to Steam" again).
#
# Nothing is bundled but the binary: Steamtimizer links only glibc and loads Wayland/X11, Vulkan and GL from the system at
# run time (graphics drivers must never be bundled). glibc is the floor, so CI builds on the oldest supported Ubuntu.
set -euo pipefail
cd "$(dirname "$0")/../.."   # repository root

OUT_DIR="${1:-dist}"
ARCH="x86_64"
TOOLS_DIR="${APPIMAGE_TOOLS_DIR:-app/target/appimage-tools}"
VERSION="$(sed -n '/^\[workspace.package\]/,/^\[/s/^version *= *"\(.*\)"/\1/p' app/Cargo.toml | head -1)"
[ -n "$VERSION" ] || { echo "could not read the version from app/Cargo.toml" >&2; exit 1; }
NAME="Steamtimizer-$VERSION-$ARCH.AppImage"
# Lets AppImageUpdate and launchers fetch newer releases from GitHub.
UPDATE_INFO="gh-releases-zsync|CyrixJD115|Steamtimizer|latest|Steamtimizer-*-$ARCH.AppImage.zsync"

# appimagetool is itself an AppImage: extract-and-run avoids needing FUSE (libfuse2) on the build machine.
export APPIMAGE_EXTRACT_AND_RUN=1
mkdir -p "$TOOLS_DIR"
APPIMAGETOOL="$TOOLS_DIR/appimagetool-$ARCH.AppImage"
if [ ! -x "$APPIMAGETOOL" ]; then
    echo "downloading appimagetool…"
    curl -fL --retry 3 -o "$APPIMAGETOOL" "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-$ARCH.AppImage"
    chmod +x "$APPIMAGETOOL"
fi

BIN="${STEAMTIMIZER_BIN:-}"
if [ -z "$BIN" ]; then
    echo "building the release binary…"
    cargo build --release --locked --manifest-path app/Cargo.toml
    BIN="app/target/release/steamtimizer"
fi

APPDIR="app/target/appdir/Steamtimizer.AppDir"
rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/applications" "$APPDIR/usr/share/icons/hicolor/256x256/apps" "$APPDIR/usr/share/doc/steamtimizer"
install -m755 "$BIN" "$APPDIR/usr/bin/steamtimizer"
install -m644 assets/steamtimizer.desktop "$APPDIR/usr/share/applications/steamtimizer.desktop"
install -m644 assets/steamtimizer.desktop "$APPDIR/steamtimizer.desktop"
install -m644 assets/steamtimizer-icon-256.png "$APPDIR/usr/share/icons/hicolor/256x256/apps/steamtimizer.png"
install -m644 assets/steamtimizer-icon-256.png "$APPDIR/steamtimizer.png"
ln -s steamtimizer.png "$APPDIR/.DirIcon"
install -m644 LICENSE "$APPDIR/usr/share/doc/steamtimizer/LICENSE"
cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
# Run Steamtimizer; arguments pass through, so `./Steamtimizer-….AppImage --help` is the command line.
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/steamtimizer" "$@"
EOF
chmod 755 "$APPDIR/AppRun"

mkdir -p "$OUT_DIR"
OUT="$(cd "$OUT_DIR" && pwd)/$NAME"
TOOL="$(readlink -f "$APPIMAGETOOL")"
APPDIR="$(readlink -f "$APPDIR")"
rm -f "$OUT" "$OUT.zsync"
# appimagetool writes the .zsync into its working directory: run it from the output folder.
(cd "$OUT_DIR" && ARCH="$ARCH" VERSION="$VERSION" "$TOOL" --no-appstream -u "$UPDATE_INFO" "$APPDIR" "$OUT")
if [ ! -f "$OUT.zsync" ]; then
    msg="no $NAME.zsync: install zsync (zsyncmake) so AppImageUpdate can find new releases"
    if [ -n "${CI:-}" ]; then echo "error: $msg" >&2; exit 1; fi
    echo "warning: $msg" >&2
fi
echo "done: $OUT_DIR/$NAME"
