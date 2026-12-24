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
# Versiones mínimas: las que piden las features de Cargo.toml (si cambian, cambiar también el README).
if ! command -v pkg-config >/dev/null; then
  echo "✗ Falta pkg-config (paquete pkgconf o pkg-config), necesario para compilar." >&2
  exit 1
fi
missing=()
while read -r lib min; do
  pkg-config --exists "$lib >= $min" 2>/dev/null && continue
  have=$(pkg-config --modversion "$lib" 2>/dev/null) || have="no instalada"
  missing+=("$lib >= $min ($have)")
done <<'LIBS'
gtk4 4.14
libadwaita-1 1.8
gtksourceview-5 5.12
poppler-glib 0.82
libspelling-1 0.1
LIBS
if (( ${#missing[@]} )); then
  echo "✗ Faltan librerías del sistema o son demasiado antiguas:" >&2
  printf '    %s\n' "${missing[@]}" >&2
  if command -v pacman >/dev/null; then
    echo "  Instálalas con: sudo pacman -S --needed gtk4 libadwaita gtksourceview5 poppler-glib libspelling" >&2
  else
    echo "  Mira la sección Requirements del README." >&2
  fi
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
for f in babel.sty english.ldf csquotes.sty biblatex.sty enumitem.sty booktabs.sty \
         geometry.sty hyperref.sty beamer.cls beamerthememetropolis.sty; do
  kpsewhich "$f" >/dev/null || missing_tex+=("$f")
done
for cmd in biber synctex; do
  command -v "$cmd" >/dev/null || missing_tex+=("$cmd")
done

# Arch y otras distros traen un tlmgr que no sirve para instalar: ahí manda el gestor de paquetes.
case "$(kpsewhich -var-value=TEXMFROOT)" in
  /usr/share*) tex_from=distro ;;
  *) tex_from=tlmgr ;;
esac

if (( ${#missing_tex[@]} )); then
  echo
  echo "⚠ A tu TeX le faltan piezas que usan las plantillas: ${missing_tex[*]}"
  if [[ $tex_from == tlmgr ]]; then
    echo "  Instálalas con:"
    echo "    tlmgr update --self && tlmgr install babel-english csquotes biblatex biber enumitem booktabs \\"
    echo "      geometry hyperref beamer beamertheme-metropolis synctex && tlmgr path add"
  elif command -v pacman >/dev/null; then
    echo "  Instálalas con:"
    echo "    sudo pacman -S --needed texlive-latex texlive-latexrecommended texlive-latexextra \\"
    echo "      texlive-bibtexextra texlive-binextra biber"
  else
    echo "  Mira la sección Requirements del README."
  fi
fi

# El español es opcional: solo hace falta para documentos en español.
if ! kpsewhich spanish.ldf >/dev/null; then
  echo
  echo "ℹ Para escribir en español falta el soporte de babel (opcional):"
  if [[ $tex_from == tlmgr ]]; then
    echo "    tlmgr install babel-spanish"
  elif command -v pacman >/dev/null; then
    echo "    sudo pacman -S --needed texlive-langspanish"
  else
    echo "    instala el paquete de español de TeX Live de tu distro"
  fi
fi
