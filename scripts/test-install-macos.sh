#!/usr/bin/env bash
# Instala desde una release falsa en una carpeta temporal, haciendose pasar por un Mac.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
export HOME="$TMP/home"
fail() { echo "FALLO: $*" >&2; exit 1; }

mkdir -p "$TMP/stubs" "$TMP/release" "$TMP/apps"
stub() { printf '#!/bin/sh\n%s\n' "$2" >"$TMP/stubs/$1"; chmod 755 "$TMP/stubs/$1"; }
stub uname 'case "$1" in -s) echo Darwin;; -m) echo arm64;; esac'
stub xattr ':'
stub pgrep 'exit 1'
command -v shasum >/dev/null || stub shasum 'shift 2; sha256sum "$@"'

ASSET=ares-connect-darwin-aarch64.app.tar.gz
release() { # mark
  local dir="$TMP/pkg-$1"
  mkdir -p "$dir/Ares Connect.app/Contents/MacOS"
  echo "$1" >"$dir/Ares Connect.app/Contents/MacOS/ares-connect"
  tar -czf "$TMP/release/$ASSET" -C "$dir" "Ares Connect.app"
  (cd "$TMP/release" && sha256sum "$ASSET" >SHA256SUMS)
}
piped() {
  PATH="$TMP/stubs:$PATH" IOSRC_APPS_DIR="$TMP/apps" IOSRC_RELEASE_URL="file://$TMP/release" \
    bash -s -- "$@" <"$ROOT/scripts/install-macos.sh" >"$TMP/out" 2>&1
}
INSTALLED="$TMP/apps/Ares Connect.app/Contents/MacOS/ares-connect"

release one
piped || fail "instalar: $(cat "$TMP/out")"
grep -qx one "$INSTALLED" || fail "no instala"
release two
piped update || fail "update: $(cat "$TMP/out")"
grep -qx two "$INSTALLED" || fail "update no reemplaza"
echo "$(printf '0%.0s' {1..64})  $ASSET" >"$TMP/release/SHA256SUMS"
piped update && fail "acepta un hash distinto"
grep -qx two "$INSTALLED" || fail "el hash malo cambia lo instalado"
piped uninstall || fail "uninstall"
[ ! -e "$TMP/apps/Ares Connect.app" ] || fail "uninstall deja la app"
echo "install-macos: ok"
