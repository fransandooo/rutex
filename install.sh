#!/usr/bin/env bash
# Instala rutex en ~/.local (sin sudo). Uso: ./install.sh [--uninstall]
set -euo pipefail
cd "$(dirname "$0")"

APP_ID=dev.fran.Rutex
BIN="$HOME/.local/bin/rutex"
DESKTOP="$HOME/.local/share/applications/$APP_ID.desktop"
ICON="$HOME/.local/share/icons/hicolor/scalable/apps/$APP_ID.svg"

if [[ "${1:-}" == "--uninstall" ]]; then
  rm -f "$BIN" "$DESKTOP" "$ICON"
  update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true
  echo "rutex desinstalado. (La caché de compilación está en ~/.cache/rutex y la configuración en ~/.config/rutex)"
  exit 0
fi

# Comprobar antes de compilar: si falta una librería, cargo da un error larguísimo y críptico.
missing=()
for lib in gtk4 libadwaita-1 gtksourceview-5 poppler-glib libspelling-1; do
  pkg-config --exists "$lib" 2>/dev/null || missing+=("$lib")
done
if (( ${#missing[@]} )); then
  echo "✗ Faltan librerías del sistema: ${missing[*]}" >&2
  echo "  En Arch: sudo pacman -S --needed gtk4 libadwaita gtksourceview5 poppler-glib libspelling" >&2
  echo "  Otras distros: mira la sección Requirements del README." >&2
  exit 1
fi

cargo build --release
install -Dm755 target/release/rutex "$BIN"
install -Dm644 data/$APP_ID.svg "$ICON"
install -Dm644 data/$APP_ID.desktop "$DESKTOP"
# Ruta absoluta: el lanzador no siempre hereda el PATH de la shell.
sed -i "s|^Exec=rutex|Exec=$BIN|" "$DESKTOP"
update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true
gtk-update-icon-cache -q -t "$HOME/.local/share/icons/hicolor" 2>/dev/null || true

echo "✓ rutex instalado en $BIN"
if ! command -v latexmk >/dev/null; then
  cat <<'MSG'

⚠ Falta TeX Live. Instálalo con:
  sudo pacman -S --needed texlive-basic texlive-latex texlive-latexrecommended \
    texlive-latexextra texlive-fontsrecommended texlive-bibtexextra texlive-mathscience \
    texlive-langspanish texlive-binextra texlive-xetex texlive-luatex biber
MSG
  exit 0
fi

# Con un TeX mínimo (TinyTeX, scheme-basic) latexmk existe pero las plantillas no compilan.
missing_tex=()
for f in babel.sty english.ldf spanish.ldf csquotes.sty biblatex.sty enumitem.sty booktabs.sty \
         geometry.sty hyperref.sty beamer.cls beamerthememetropolis.sty; do
  kpsewhich "$f" >/dev/null || missing_tex+=("$f")
done
for cmd in biber synctex; do
  command -v "$cmd" >/dev/null || missing_tex+=("$cmd")
done
if (( ${#missing_tex[@]} )); then
  echo
  echo "⚠ A tu TeX le faltan piezas que usan las plantillas: ${missing_tex[*]}"
  if command -v tlmgr >/dev/null; then
    echo "  Instálalas con:"
    echo "    tlmgr install babel-english babel-spanish csquotes biblatex biber enumitem booktabs \\"
    echo "      geometry hyperref beamer beamertheme-metropolis synctex && tlmgr path add"
  else
    echo "  Mira la sección Requirements del README."
  fi
fi
