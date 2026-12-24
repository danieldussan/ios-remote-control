#!/usr/bin/env bash
# Instala sobre una copia falsa con el nombre anterior, en un prefijo y un HOME temporales.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TMP="$(mktemp -d)"
trap 'rm -r "$TMP"' EXIT
export HOME="$TMP/home"
unset XDG_CONFIG_HOME
PREFIX="$TMP/prefix"

fail() { echo "FALLO: $*" >&2; exit 1; }

OLD=(
  "$PREFIX/lib/ios-remote-control/ios-remote-desktop"
  "$PREFIX/lib/ios-remote-control/ios-agent"
  "$PREFIX/bin/ios-remote-control"
  "$PREFIX/share/applications/ios-remote-control.desktop"
  "$PREFIX/share/icons/hicolor/32x32/apps/ios-remote-desktop.png"
  "$PREFIX/share/icons/hicolor/512x512/apps/ios-remote-desktop.png"
)
KEPT=("$HOME/.config/ios-remote-control/access.key" "$HOME/.config/ares-connect/access.key")
for f in "${OLD[@]}" "${KEPT[@]}" "$TMP/from/ares-connect" "$TMP/from/ares-connect-agent"; do
  mkdir -p "${f%/*}" && echo x >"$f" && chmod 755 "$f"
done

run() { "$ROOT/scripts/install-linux.sh" --prefix "$PREFIX" --from "$TMP/from" "$@" >/dev/null; }

run
for f in "${OLD[@]}" "$PREFIX/lib/ios-remote-control"; do
  [ ! -e "$f" ] && [ ! -L "$f" ] || fail "queda la copia anterior: $f"
done
for f in lib/ares-connect/ares-connect lib/ares-connect/ares-connect-agent bin/ares-connect \
  share/applications/ares-connect.desktop share/icons/hicolor/512x512/apps/ares-connect.png; do
  [ -e "$PREFIX/$f" ] || fail "falta $f"
done
grep -qx 'Name=Ares Connect' "$PREFIX/share/applications/ares-connect.desktop" || fail "nombre del lanzador"

run --uninstall
[ -z "$(find "$PREFIX" ! -type d ! -name '*.cache')" ] && [ ! -e "$PREFIX/lib/ares-connect" ] || fail "uninstall deja archivos"
for f in "${KEPT[@]}"; do [ -f "$f" ] || fail "se borraron los ajustes: $f"; done
echo "install-linux: ok"
