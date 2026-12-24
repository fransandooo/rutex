#!/usr/bin/env bash
# Makes dist/rutex.app and dist/rutex-macos-<arch>.dmg with everything inside but
# TeX. Needs Homebrew's gtk4 libadwaita gtksourceview5 poppler libspelling
# adwaita-icon-theme librsvg dylibbundler, and `cargo build --release` done.
set -euo pipefail
cd "$(dirname "$0")/../.."

BREW=$(brew --prefix)
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
APP=dist/rutex.app
C=$APP/Contents
RES=$C/Resources
rm -rf "$APP"
# The libraries go in a folder called "lib" because enchant looks for its
# dictionaries' modules in "lib/enchant-2" next to itself only if it is in one.
LIB=$C/Frameworks/lib
mkdir -p "$C/MacOS" "$LIB/enchant-2" "$RES/share/glib-2.0/schemas" "$RES/share/icons" "$RES/lib/gdk-pixbuf-2.0/loaders"
cp target/release/rutex "$C/MacOS/rutex"

# Data the libraries read at run time.
cp "$BREW"/share/glib-2.0/schemas/*.xml "$RES/share/glib-2.0/schemas/"
glib-compile-schemas "$RES/share/glib-2.0/schemas"
rm "$RES"/share/glib-2.0/schemas/*.xml
cp -RL "$BREW/share/gtksourceview-5" "$RES/share/"
mkdir -p "$RES/share/icons/Adwaita" "$RES/share/icons/hicolor"
cp -RL "$BREW/share/icons/Adwaita/symbolic" "$BREW/share/icons/Adwaita/index.theme" "$RES/share/icons/Adwaita/"
[[ -f "$BREW/share/icons/hicolor/index.theme" ]] && cp -L "$BREW/share/icons/hicolor/index.theme" "$RES/share/icons/hicolor/"
[[ -d "$BREW/share/poppler" ]] && cp -RL "$BREW/share/poppler" "$RES/share/"

# Image loaders, if this gdk-pixbuf still has them as separate files.
fix=(-x "$C/MacOS/rutex")
for so in "$BREW"/lib/gdk-pixbuf-2.0/2.10.0/loaders/*svg*.so "$BREW"/lib/gdk-pixbuf-2.0/2.10.0/loaders/*svg*.dylib; do
  [[ -f "$so" ]] || continue
  cp -L "$so" "$RES/lib/gdk-pixbuf-2.0/loaders/"
  fix+=(-x "$RES/lib/gdk-pixbuf-2.0/loaders/$(basename "$so")")
done
if ls "$RES"/lib/gdk-pixbuf-2.0/loaders/* >/dev/null 2>&1; then
  GDK_PIXBUF_MODULEDIR="$RES/lib/gdk-pixbuf-2.0/loaders" gdk-pixbuf-query-loaders \
    | sed "s|\"[^\"]*/loaders/|\"@executable_path/../Resources/lib/gdk-pixbuf-2.0/loaders/|" > "$RES/lib/gdk-pixbuf-2.0/loaders.cache"
fi

# Spelling: the system's own checker (AppleSpell) and whatever else there is.
for so in "$BREW"/lib/enchant-2/*applespell* "$BREW"/lib/enchant-2/*hunspell*; do
  [[ -f "$so" ]] || continue
  cp -L "$so" "$LIB/enchant-2/"
  fix+=(-x "$LIB/enchant-2/$(basename "$so")")
done

# Libraries, with their paths rewritten to the ones inside the app.
chmod -R u+w "$APP"
dylibbundler -of -cd -b "${fix[@]}" -d "$LIB" -p @executable_path/../Frameworks/lib/ -s "$BREW/lib" >/dev/null

# Modules also carry their own name, still the one they had in Homebrew.
for so in "$RES"/lib/gdk-pixbuf-2.0/loaders/* "$LIB"/enchant-2/*; do
  [[ -f "$so" ]] && install_name_tool -id "@rpath/$(basename "$so")" "$so" 2>/dev/null
done

# Icon: every size macOS asks for, from the same drawing.
SET=$(mktemp -d)/rutex.iconset
mkdir "$SET"
for s in 16 32 128 256 512; do
  rsvg-convert -w $s -h $s data/dev.fran.Rutex.svg -o "$SET/icon_${s}x$s.png"
  rsvg-convert -w $((s * 2)) -h $((s * 2)) data/dev.fran.Rutex.svg -o "$SET/icon_${s}x$s@2x.png"
done
iconutil -c icns "$SET" -o "$RES/rutex.icns"

cat > "$C/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>dev.fran.Rutex</string>
  <key>CFBundleName</key><string>rutex</string>
  <key>CFBundleExecutable</key><string>rutex</string>
  <key>CFBundleIconFile</key><string>rutex</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>$(sw_vers -productVersion | cut -d. -f1).0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSLocalNetworkUsageDescription</key><string>To open the document on your phone.</string>
  <key>CFBundleDocumentTypes</key><array><dict>
    <key>CFBundleTypeName</key><string>LaTeX document</string>
    <key>CFBundleTypeRole</key><string>Editor</string>
    <key>LSHandlerRank</key><string>Alternate</string>
    <key>CFBundleTypeExtensions</key><array><string>tex</string><string>bib</string></array>
  </dict></array>
</dict></plist>
PLIST

# Signed without an Apple account: Apple Silicon refuses to run unsigned code.
find "$C/Frameworks" "$RES/lib" -type f \( -name '*.dylib' -o -name '*.so' \) -exec codesign --force --sign - {} +
codesign --force --sign - "$APP"

DMG=dist/rutex-macos-$(uname -m).dmg
STAGE=$(mktemp -d)
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
rm -f "$DMG"
hdiutil create -quiet -volname rutex -srcfolder "$STAGE" -format UDZO "$DMG"
echo "$DMG"
