#!/usr/bin/env bash
# Makes dist/rutex-windows-x64.zip from an MSYS2 UCRT64 shell, with everything
# inside but TeX, after `cargo build --release`.
set -euo pipefail
cd "$(dirname "$0")/../.."

P=/ucrt64
OUT=dist/rutex
rm -rf "$OUT"
mkdir -p "$OUT/bin" "$OUT/share/glib-2.0/schemas" "$OUT/share/icons/Adwaita" "$OUT/share/icons/hicolor" "$OUT/lib"
cp target/release/rutex.exe "$OUT/bin/"

# GTK starts these to open files and folders.
cp $P/bin/gspawn-win64-helper*.exe "$OUT/bin/" 2>/dev/null || true
cp $P/bin/gdbus.exe "$OUT/bin/" 2>/dev/null || true

# Modules loaded by name at run time: ldd doesn't see them from the program.
[[ -d $P/lib/gdk-pixbuf-2.0 ]] && cp -r $P/lib/gdk-pixbuf-2.0 "$OUT/lib/"
[[ -d $P/lib/enchant-2 ]] && cp -r $P/lib/enchant-2 "$OUT/lib/"
find "$OUT/lib" -name '*.a' -delete

# Every library, and the libraries of those.
find "$OUT" \( -name '*.exe' -o -name '*.dll' \) -print0 \
  | xargs -0 -n1 ldd 2>/dev/null | awk '$3 ~ /^\/ucrt64\// {print $3}' | sort -u \
  | xargs -I{} cp -n {} "$OUT/bin/"

cp $P/share/glib-2.0/schemas/*.xml "$OUT/share/glib-2.0/schemas/"
glib-compile-schemas "$OUT/share/glib-2.0/schemas"
rm "$OUT"/share/glib-2.0/schemas/*.xml
cp -r $P/share/gtksourceview-5 "$OUT/share/"
cp -r $P/share/icons/Adwaita/symbolic $P/share/icons/Adwaita/index.theme "$OUT/share/icons/Adwaita/"
cp $P/share/icons/hicolor/index.theme "$OUT/share/icons/hicolor/" 2>/dev/null || true
for d in poppler hunspell enchant-2 enchant; do
  [[ -d $P/share/$d ]] && cp -r $P/share/$d "$OUT/share/"
done

( cd dist && rm -f rutex-windows-x64.zip && zip -qr rutex-windows-x64.zip rutex )
echo dist/rutex-windows-x64.zip
