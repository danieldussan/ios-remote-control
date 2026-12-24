#!/usr/bin/env bash
# Instala la app en Linux (cualquier distro: Arch, Fedora, Debian...).
# Uso: install-linux.sh [install|update|uninstall]
#
#   curl -fsSL <release>/install-linux.sh | bash                  # tu usuario -> ~/.local (sin root)
#   curl -fsSL <release>/install-linux.sh | sudo bash -s -- --system   # todo el sistema -> /usr/local
#
# Antes de descargar, ofrece instalar lo que falte (pide sudo solo para eso).
# Opciones: --yes (no preguntar)  --no-deps  --system  --prefix DIR  --from DIR (carpeta con los binarios)  --uninstall
# Dentro del repo usa lo compilado (scripts/build-desktop.sh --bundles deb); sin eso, y siempre
# con `update`, descarga la ultima release y comprueba su SHA-256.
set -euo pipefail

BASE="${IOSRC_RELEASE_URL:-https://github.com/danieldussan/ares-connect-releases/releases/latest/download}"
ASSET=ares-connect-linux-x86_64.tar.gz

die() { echo "$*" >&2; exit 1; }

usage() { echo "uso: install-linux.sh [install|update|uninstall] [--yes] [--no-deps] [--system] [--prefix DIR] [--from DIR]"; }

# Lo que la app necesita del sistema. GTK llega como dependencia de WebKitGTK.
prerequisites() {
  local manager webkit need=() install=() root=()
  if command -v pacman >/dev/null; then manager=pacman webkit=webkit2gtk-4.1 install=(pacman -S --needed --noconfirm)
  elif command -v apt-get >/dev/null; then manager=apt webkit=libwebkit2gtk-4.1-0 install=(apt-get install -y)
  elif command -v dnf >/dev/null; then manager=dnf webkit=webkit2gtk4.1 install=(dnf install -y)
  elif command -v zypper >/dev/null; then manager=zypper webkit=libwebkit2gtk-4_1-0 install=(zypper install -y)
  else
    echo "  (aviso: distro no reconocida; instala WebKitGTK 4.1 y usbmuxd)"
    return
  fi
  # Sin `grep -q`: cerraria la tuberia antes de tiempo y con pipefail pareceria que falta.
  { command -v ldconfig >/dev/null && ldconfig -p || /sbin/ldconfig -p; } 2>/dev/null |
    grep 'libwebkit2gtk-4\.1\.so' >/dev/null || need+=("$webkit")
  command -v usbmuxd >/dev/null || [ -x /usr/sbin/usbmuxd ] || need+=(usbmuxd)
  [ ${#need[@]} -gt 0 ] || return 0

  [ "$(id -u)" = 0 ] || root=(sudo)
  local command="${root[*]} ${install[*]} ${need[*]}"
  echo "Faltan paquetes del sistema: ${need[*]}"
  if [ "$YES" != 1 ]; then
    local answer=""
    # Con `curl | bash` la entrada es el propio script: se pregunta en la terminal.
    if { : </dev/tty; } 2>/dev/null; then
      read -r -p "¿Instalarlos con '${command# }'? [s/N] " answer </dev/tty
    fi
    case "$answer" in
      s | S | y | Y) ;;
      *) echo "  Sin instalarlos. Para hacerlo despues: ${command# }"; return ;;
    esac
  fi
  if [ "$manager" = apt ]; then "${root[@]}" apt-get update </dev/null; fi
  "${root[@]}" "${install[@]}" "${need[@]}" </dev/null || die "No se pudieron instalar: ${need[*]}"
}

sha256() { sha256sum "$1" | awk '{print $1}'; }

fetch() {
  curl -fsSL "$BASE/$1" -o "$2" || die "No se pudo descargar $BASE/$1"
}

# Deja el paquete verificado en $FROM. No toca nada del destino si algo falla.
download() {
  local tmp want
  [ "$(uname -s) $(uname -m)" = "Linux x86_64" ] || die "Solo hay paquete para Linux x86_64."
  tmp="$(mktemp -d)"
  # shellcheck disable=SC2064 # la ruta se fija ahora, no al salir
  trap "rm -r '$tmp'" EXIT
  fetch "$ASSET" "$tmp/$ASSET"
  fetch SHA256SUMS "$tmp/SHA256SUMS"
  want="$(awk -v f="$ASSET" '$2 == f || $2 == "*" f {print $1}' "$tmp/SHA256SUMS")"
  [ -n "$want" ] && [ "$(sha256 "$tmp/$ASSET")" = "$want" ] || die "El SHA-256 de $ASSET no coincide: no se instala."
  tar -xzf "$tmp/$ASSET" -C "$tmp"
  FROM="$tmp"
  ICONS="$tmp/icons"
}

# Las llaves hacen que bash lea todo antes de ejecutar: con `curl | bash`, una descarga cortada
# no deja la instalacion a medias.
{
ROOT="" PREFIX="${HOME}/.local" FROM="" ICONS="" ACTION=install YES=0 DEPS=1

# Con `curl | bash` no hay archivo de script ni repo.
if [ -f "${BASH_SOURCE[0]:-}" ]; then
  ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
  ICONS="$ROOT/desktop/src-tauri/icons"
fi

while [ $# -gt 0 ]; do
  case "$1" in
    install | update | uninstall) ACTION="$1" ;;
    --system) PREFIX=/usr/local ;;
    --yes) YES=1 ;;
    --no-deps) DEPS=0 ;;
    --prefix) PREFIX="$2"; shift ;;
    --from) FROM="$2"; shift ;;
    --uninstall) ACTION=uninstall ;;
    -h|--help) usage; exit 0 ;;
    *) echo "opcion desconocida: $1" >&2; usage >&2; exit 2 ;;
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

if [ "$ACTION" = uninstall ]; then
  remove_copy ares-connect "$APP" "$AGENT" ares-connect
  refresh
  echo "Desinstalada de $PREFIX"
  exit 0
fi

if [ -z "$FROM" ]; then
  if [ "$ACTION" = install ] && [ -n "$ROOT" ] && [ -x "$ROOT/desktop/src-tauri/target/release/$APP" ]; then
    FROM="$ROOT/desktop/src-tauri/target/release"
  else
    if [ "$DEPS" = 1 ]; then prerequisites; fi
    download
  fi
fi
for f in "$APP" "$AGENT"; do
  [ -x "$FROM/$f" ] || die "Falta $FROM/$f"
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
exit 0
}
