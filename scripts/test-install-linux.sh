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
# Sin binarios locales: descarga el .tar.gz, por `curl ... | bash` y sin el repo alrededor.
release() { # mark
  local dir="$TMP/pkg-$1" name=ares-connect-linux-x86_64.tar.gz
  mkdir -p "$dir/icons" "$TMP/release"
  echo "$1" >"$dir/ares-connect"; echo "$1" >"$dir/ares-connect-agent"; echo png >"$dir/icons/32x32.png"
  chmod 755 "$dir/ares-connect" "$dir/ares-connect-agent"
  tar -czf "$TMP/release/$name" -C "$dir" ares-connect ares-connect-agent icons
  (cd "$TMP/release" && sha256sum "$name" >SHA256SUMS)
}
# Sin --no-deps el instalador tocaria los paquetes de esta maquina.
piped() { # prefix action...
  local prefix="$1"
  shift
  (cd "$TMP" && IOSRC_RELEASE_URL="file://$TMP/release" bash -s -- --no-deps --prefix "$prefix" "$@" \
    <"$ROOT/scripts/install-linux.sh" >"$TMP/out" 2>&1)
}
DL="$TMP/downloaded"
AGENT="$DL/lib/ares-connect/ares-connect-agent"

release one
piped "$DL" || fail "descarga: $(cat "$TMP/out")"
grep -qx one "$AGENT" || fail "no instala lo descargado"
[ -f "$DL/share/icons/hicolor/32x32/apps/ares-connect.png" ] || fail "faltan los iconos descargados"

release two
piped "$DL" update || fail "update: $(cat "$TMP/out")"
grep -qx two "$AGENT" || fail "update no reemplaza"

echo "$(printf '0%.0s' {1..64})  ares-connect-linux-x86_64.tar.gz" >"$TMP/release/SHA256SUMS"
piped "$DL" update && fail "acepta un hash distinto"
grep -qx two "$AGENT" || fail "el hash malo cambia lo instalado"
piped "$TMP/badsum" && fail "instala con un hash distinto"
[ ! -e "$TMP/badsum" ] || fail "el hash malo deja archivos"

piped "$DL" uninstall || fail "uninstall descargado"
[ -z "$(find "$DL" ! -type d ! -name '*.cache')" ] || fail "uninstall descargado deja archivos"
# Lo que falta se instala con el gestor de la distro; `sudo` y compañia son de mentira.
mkdir -p "$TMP/stubs"
stub() { printf '#!/bin/sh\n%s\n' "$2" >"$TMP/stubs/$1"; chmod 755 "$TMP/stubs/$1"; }
stub pacman ':'
stub ldconfig ':'
stub id 'echo 1000'
stub sudo "echo \"\$*\" >>'$TMP/sudo.log'"
release three
deps() {
  (cd "$TMP" && PATH="$TMP/stubs:$PATH" IOSRC_RELEASE_URL="file://$TMP/release" setsid -w bash -s -- \
    --prefix "$TMP/deps" "$@" <"$ROOT/scripts/install-linux.sh" >"$TMP/out" 2>&1)
}
deps || fail "sin terminal: $(cat "$TMP/out")"
[ ! -e "$TMP/sudo.log" ] || fail "instala paquetes sin preguntar"
grep -q 'Para hacerlo despues: sudo pacman' "$TMP/out" || fail "no dice como instalarlos"
deps --yes || fail "--yes: $(cat "$TMP/out")"
grep -q '^pacman -S --needed --noconfirm webkit2gtk-4.1' "$TMP/sudo.log" || fail "no instala lo que falta"
echo "install-linux: ok"
