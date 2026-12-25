#!/usr/bin/env bash
# Instala rutex en ~/.local (sin sudo). Uso: ./install.sh [--prebuilt | --uninstall]
#
# Dentro del repositorio lo compila. Con --prebuilt, si no se puede compilar o si se
# ejecuta suelto (curl … | bash), descarga el programa ya compilado de la última versión.
set -euo pipefail

APP_ID=dev.fran.Rutex
REPO=fransandooo/rutex
BIN="$HOME/.local/bin/rutex"
DESKTOP="$HOME/.local/share/applications/$APP_ID.desktop"
ICON="$HOME/.local/share/icons/hicolor/scalable/apps/$APP_ID.svg"

if [[ "${1:-}" == "--uninstall" ]]; then
  # El LaTeX que instaló rutex se va con él; el historial de versiones, no.
  rm -rf "$HOME/.local/share/rutex/tex" "$HOME"/.local/share/rutex/TinyTeX-*
  rm -f "$BIN" "$DESKTOP" "$ICON"
  update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true
  echo "rutex desinstalado. (La caché de compilación está en ~/.cache/rutex y la configuración en ~/.config/rutex)"
  exit 0
fi

# Menú de aplicaciones.
register() {
  # Ruta absoluta: el lanzador no siempre hereda el PATH de la shell.
  sed -i "s|^Exec=rutex|Exec=$BIN|" "$DESKTOP"
  update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true
  gtk-update-icon-cache -q -t "$HOME/.local/share/icons/hicolor" 2>/dev/null || true
  echo "✓ rutex instalado en $BIN"
}

prebuilt() {
  if [[ $(uname -sm) != "Linux x86_64" ]]; then
    echo "✗ Solo hay versión compilada para Linux x86_64." >&2
    exit 1
  fi
  local raw=https://raw.githubusercontent.com/$REPO/main/data
  mkdir -p "${BIN%/*}" "${DESKTOP%/*}" "${ICON%/*}"
  new=$(mktemp "$BIN.XXXX") # global: la usa el trap al salir
  trap 'rm -f "$new"' EXIT
  echo "Descargando rutex…"
  curl -fL --progress-bar "https://github.com/$REPO/releases/latest/download/rutex-linux-x86_64.AppImage" -o "$new"
  curl -fsSL "$raw/$APP_ID.desktop" -o "$DESKTOP"
  curl -fsSL "$raw/$APP_ID.svg" -o "$ICON"
  chmod 755 "$new"
  mv "$new" "$BIN"
  register
  command -v latexmk >/dev/null || echo "  La primera vez que lo abras instalará también LaTeX."
  exit 0
}

here=$(dirname "${BASH_SOURCE[0]:-/nonexistent/x}")
if [[ "${1:-}" == "--prebuilt" || ! -f "$here/Cargo.toml" ]]; then
  prebuilt
fi
cd "$here"

# Comprobar antes de compilar: si falta una librería, cargo da un error larguísimo y críptico.
# Versiones mínimas: las que piden las features de Cargo.toml (si cambian, cambiar también el README).
missing=()
for tool in cargo pkg-config; do
  command -v "$tool" >/dev/null || missing+=("$tool")
done
if command -v pkg-config >/dev/null; then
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
fi
if (( ${#missing[@]} )); then
  echo "Para compilar rutex faltan estas piezas o son demasiado antiguas:"
  printf '    %s\n' "${missing[@]}"
  if command -v pacman >/dev/null; then
    echo "  (se instalan con: sudo pacman -S --needed rust pkgconf gtk4 libadwaita gtksourceview5 poppler-glib libspelling)"
  fi
  echo "Uso la versión ya compilada, que no las necesita."
  prebuilt
fi

cargo build --release
install -Dm755 target/release/rutex "$BIN"
install -Dm644 data/$APP_ID.svg "$ICON"
install -Dm644 data/$APP_ID.desktop "$DESKTOP"
register
if ! command -v latexmk >/dev/null; then
  echo "  La primera vez que lo abras instalará también LaTeX."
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
