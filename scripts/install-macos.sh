#!/usr/bin/env bash
# Instala la app en macOS con Apple Silicon. Uso: install-macos.sh [install|update|uninstall]
#
#   curl -fsSL <release>/install-macos.sh | bash
#
# La app no esta firmada por Apple: esto quita la cuarentena a la copia que instala.
set -euo pipefail

BASE="${IOSRC_RELEASE_URL:-https://github.com/danieldussan/ares-connect-releases/releases/latest/download}"
ASSET=ares-connect-darwin-aarch64.app.tar.gz
APP="Ares Connect.app"

die() { echo "$*" >&2; exit 1; }

fetch() { curl -fsSL "$BASE/$1" -o "$2" || die "No se pudo descargar $BASE/$1"; }

main() {
  local action="${1:-install}" apps="${IOSRC_APPS_DIR:-/Applications}" want
  case "$action" in
    install | update | uninstall) ;;
    *) die "uso: install-macos.sh [install|update|uninstall]" ;;
  esac
  [ "$(uname -s) $(uname -m)" = "Darwin arm64" ] || die "Solo hay app para macOS con Apple Silicon (M1 o posterior)."
  # Sin permiso de administrador, la carpeta Aplicaciones del usuario.
  [ -w "$apps" ] || apps="$HOME/Applications"
  ! pgrep -x ares-connect >/dev/null 2>&1 || die "Cierra Ares Connect y vuelve a ejecutar esto."

  if [ "$action" = uninstall ]; then
    rm -rf "${apps:?}/$APP"
    echo "Desinstalada de $apps"
    return
  fi

  tmp="$(mktemp -d)"
  trap 'rm -rf "$tmp"' EXIT
  fetch "$ASSET" "$tmp/$ASSET"
  fetch SHA256SUMS "$tmp/SHA256SUMS"
  want="$(awk -v f="$ASSET" '$2 == f || $2 == "*" f {print $1}' "$tmp/SHA256SUMS")"
  [ -n "$want" ] && [ "$(shasum -a 256 "$tmp/$ASSET" | awk '{print $1}')" = "$want" ] ||
    die "El SHA-256 de $ASSET no coincide: no se instala."
  tar -xzf "$tmp/$ASSET" -C "$tmp"
  [ -d "$tmp/$APP" ] || die "El paquete no trae $APP"

  # La anterior se aparta hasta que la nueva esta en su sitio.
  mkdir -p "$apps"
  if [ -d "$apps/$APP" ]; then mv "$apps/$APP" "$tmp/anterior"; fi
  if ! mv "$tmp/$APP" "$apps/$APP"; then
    [ ! -d "$tmp/anterior" ] || mv "$tmp/anterior" "$apps/$APP"
    die "No se pudo copiar la app en $apps"
  fi
  xattr -dr com.apple.quarantine "$apps/$APP" 2>/dev/null || true
  echo "Instalada en $apps/$APP"
}

# Todo dentro de una funcion: con `curl | bash` una descarga cortada no ejecuta la mitad.
main "$@"
