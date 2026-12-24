#!/usr/bin/env bash
# Instala la app ya compilada en Linux (cualquier distro: Arch, Fedora, Debian...).
#
#   scripts/install-linux.sh                 # solo tu usuario  -> ~/.local   (sin root)
#   sudo scripts/install-linux.sh --system   # todo el sistema  -> /usr/local
#   scripts/install-linux.sh --uninstall     # quitarla
#
# Opciones: --prefix DIR (otro destino)  --from DIR (carpeta con los binarios)
# Primero hay que compilar:  scripts/build-desktop.sh --bundles deb
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PREFIX="${HOME}/.local"
FROM="$ROOT/desktop/src-tauri/target/release"
ICONS="$ROOT/desktop/src-tauri/icons"
UNINSTALL=0

while [ $# -gt 0 ]; do
  case "$1" in
    --system) PREFIX=/usr/local ;;
    --prefix) PREFIX="$2"; shift ;;
    --from) FROM="$2"; shift ;;
    --uninstall) UNINSTALL=1 ;;
    -h|--help) sed -n '2,10p' "$0"; exit 0 ;;
    *) echo "opcion desconocida: $1" >&2; exit 2 ;;
  esac
  shift
done

APP=ares-connect
AGENT=ares-connect-agent
LIB="$PREFIX/lib/ares-connect"
BIN="$PREFIX/bin/ares-connect"
DESKTOP="$PREFIX/share/applications/ares-connect.desktop"
ICON_DIR="$PREFIX/share/icons/hicolor"

# Borra solo lo que este script instala; la carpeta se va si queda vacia.
# uso: remove_copy CARPETA BINARIO AGENTE COMANDO
remove_copy() {
  local lib="$PREFIX/lib/$1"
  rm -f "$lib/$2" "$lib/$3" "$PREFIX/bin/$4" "$PREFIX/share/applications/$4.desktop" "$ICON_DIR"/*/apps/"$2".png
  [ ! -d "$lib" ] || rmdir "$lib" || echo "  (aviso: $lib tiene otros archivos; se conserva)"
}

refresh() {
  command -v update-desktop-database >/dev/null && update-desktop-database "$PREFIX/share/applications" 2>/dev/null || true
  command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t "$ICON_DIR" 2>/dev/null || true
}

if [ "$UNINSTALL" = 1 ]; then
  remove_copy ares-connect "$APP" "$AGENT" ares-connect
  refresh
  echo "Desinstalada de $PREFIX"
  exit 0
fi

for f in "$APP" "$AGENT"; do
  [ -x "$FROM/$f" ] || { echo "Falta $FROM/$f. Compila antes: scripts/build-desktop.sh --bundles deb" >&2; exit 1; }
done

# El agente (sidecar) tiene que estar junto al ejecutable de la app.
mkdir -p "$LIB" "$(dirname "$BIN")" "$(dirname "$DESKTOP")"
install -m 755 "$FROM/$APP" "$LIB/$APP"
install -m 755 "$FROM/$AGENT" "$LIB/$AGENT"
ln -sf "$LIB/$APP" "$BIN"

for spec in "32x32:32x32.png" "128x128:128x128.png" "256x256:128x128@2x.png" "512x512:icon.png"; do
  size="${spec%%:*}"; file="${spec#*:}"
  [ -f "$ICONS/$file" ] || continue
  mkdir -p "$ICON_DIR/$size/apps"
  install -m 644 "$ICONS/$file" "$ICON_DIR/$size/apps/$APP.png"
done

# Ruta absoluta: no depende de que el indice de iconos del tema este actualizado.
ICON_FILE="$ICON_DIR/512x512/apps/$APP.png"
[ -f "$ICON_FILE" ] || ICON_FILE="$ICON_DIR/128x128/apps/$APP.png"

cat > "$DESKTOP" <<EOF
[Desktop Entry]
Type=Application
Name=Ares Connect
Comment=Control remoto de iPhone
Exec=$LIB/$APP
Icon=$ICON_FILE
Terminal=false
Categories=Development;
StartupWMClass=$APP
EOF
chmod 644 "$DESKTOP"
# La instalacion con el nombre anterior. Los ajustes (~/.config) no se tocan.
remove_copy ios-remote-control ios-remote-desktop ios-agent ios-remote-control
refresh

echo "Instalada en $PREFIX"
echo "  Lanzador:  buscala como \"Ares Connect\" en tu menu de aplicaciones"
echo "  Terminal:  $BIN"
case ":$PATH:" in *":$PREFIX/bin:"*) ;; *) echo "  (aviso: $PREFIX/bin no esta en tu PATH; el lanzador funciona igual)";; esac
command -v usbmuxd >/dev/null || echo "  (aviso: para el modo USB instala el paquete usbmuxd)"
