#!/usr/bin/env bash
# Makes dist/rutex-linux-<arch>.AppImage, a single file that runs on any
# distribution: it brings every library, also the C one. After `cargo build
# --release`, as root in an Arch container, since it installs rutex in /usr.
set -euo pipefail
cd "$(dirname "$0")/../.."

# https://github.com/pkgforge-dev/Anylinux-AppImages (MIT), a fixed version of it.
COMMIT=da09b84720cd22383a6e06137512d8fb3d850286
SHA256=307e8cb8a24e8610d8752461c0c1f2d75755524323cdfbc7f1d8c4793fa54340

pacman -S --noconfirm --needed patchelf binutils xorg-server-xvfb dbus wget strace zsync hunspell hunspell-en_us hunspell-es_es >/dev/null
tool=$(mktemp)
curl -sSfL "https://raw.githubusercontent.com/pkgforge-dev/Anylinux-AppImages/$COMMIT/useful-tools/quick-sharun.sh" -o "$tool"
echo "$SHA256  $tool" | sha256sum -c --quiet
chmod +x "$tool"

install -Dm755 target/release/rutex /usr/bin/rutex
install -Dm644 data/dev.fran.Rutex.svg /usr/share/icons/hicolor/scalable/apps/dev.fran.Rutex.svg
install -Dm644 data/dev.fran.Rutex.desktop /usr/share/applications/dev.fran.Rutex.desktop

export APPDIR=$PWD/dist/AppDir OUTPATH=$PWD/dist OUTNAME=rutex-linux-$(uname -m).AppImage
# Without graphics drivers, 50 MB: it uses the ones of the system.
export USE_HOST_DRIVERS=1
export ICON=/usr/share/icons/hicolor/scalable/apps/dev.fran.Rutex.svg
export DESKTOP=/usr/share/applications/dev.fran.Rutex.desktop
rm -rf "$APPDIR"
"$tool" /usr/bin/rutex /usr/lib/enchant-2/*hunspell*
cp -r /usr/share/gtksourceview-5 /usr/share/hunspell /usr/share/poppler "$APPDIR/share/" 2>/dev/null || true
"$tool" --make-appimage
echo "$OUTPATH/$OUTNAME"
