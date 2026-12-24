#!/usr/bin/env bash
# Prueba install-mcp.sh sin tocar nada real: HOME temporal, release local y claude/uv falsos.
# El PATH solo tiene las herramientas enlazadas abajo, asi que el claude de verdad no se alcanza.
set -euo pipefail

SCRIPT="$(cd "$(dirname "$0")" && pwd)/install-mcp.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

mkdir -p "$TMP/tools" "$TMP/fake" "$TMP/release"
for t in bash uname mkdir mv rm chmod cat grep readlink mktemp awk curl sha256sum cygpath; do
  p="$(command -v "$t")" && ln -s "$p" "$TMP/tools/$t"
done

agent() { # archivo marca
  printf '#!/usr/bin/env bash\n# %s\necho "uso: ios-agent serve | mcp | devmode [check|activate]" >&2\nexit 1\n' "$2" >"$1"
  chmod +x "$1"
}
printf '#!/usr/bin/env bash\necho "$*" >>"$HOME/claude.log"\n' >"$TMP/fake/claude"
printf '#!/usr/bin/env bash\necho "ios-agent v0.1.0"\n' >"$TMP/fake/uv"
chmod +x "$TMP/fake/"*

ASSET=ios-agent-x86_64-unknown-linux-gnu
[ "$(uname -s)" = Darwin ] && ASSET=ios-agent-aarch64-apple-darwin
agent "$TMP/release/$ASSET" release-1
(cd "$TMP/release" && sha256sum "$ASSET" >SHA256SUMS)

run() { # caso path-extra args...
  local home="$TMP/$1" extra="$2"
  shift 2
  mkdir -p "$home"
  env -i HOME="$home" PATH="$extra$TMP/tools" IOSRC_RELEASE_URL="file://$TMP/release" \
    bash "$SCRIPT" "$@" >"$home/out" 2>&1
}
fail() { echo "FALLA: $1" >&2; cat "$TMP"/*/out >&2; exit 1; }
has() { grep -qF -- "$2" "$1" || fail "'$2' no esta en $1"; }

# Descarga, verifica y registra.
run fresh "$TMP/fake/uv-none:" install 2>/dev/null || fail "install sin claude"
BIN="$TMP/fresh/.local/bin/ios-agent"
has "$BIN" release-1
has "$TMP/fresh/out" '"args": ["mcp"]'
has "$TMP/fresh/out" "$BIN"

mkdir -p "$TMP/claude" && ln -s "$TMP/fake/claude" "$TMP/claude/claude"
run reg "$TMP/claude:" install || fail "install con claude"
has "$TMP/reg/claude.log" "mcp add --scope user iphone -- $TMP/reg/.local/bin/ios-agent mcp"

agent "$TMP/release/$ASSET" release-2
(cd "$TMP/release" && sha256sum "$ASSET" >SHA256SUMS)
run reg "$TMP/claude:" update || fail "update"
has "$TMP/reg/.local/bin/ios-agent" release-2

run reg "$TMP/claude:" uninstall || fail "uninstall"
[ ! -e "$TMP/reg/.local/bin/ios-agent" ] || fail "uninstall deja el binario"
has "$TMP/reg/claude.log" "mcp remove --scope user iphone"

# Un hash distinto no instala nada.
echo "$(printf '0%.0s' {1..64})  $ASSET" >"$TMP/release/SHA256SUMS"
run badsum "$TMP/claude:" install && fail "acepta un hash distinto"
[ -z "$(ls -A "$TMP/badsum/.local/bin" 2>/dev/null)" ] || fail "quedan archivos tras el hash malo"
[ ! -e "$TMP/badsum/claude.log" ] || fail "registra tras el hash malo"

# La app instalada gana y no se descarga nada.
LIB="$TMP/app/.local/lib/ios-remote-control"
mkdir -p "$LIB" && agent "$LIB/ios-agent" app
run app "$TMP/claude:" install || fail "install con app"
has "$TMP/app/claude.log" "-- $LIB/ios-agent mcp"
[ ! -e "$TMP/app/.local/bin/ios-agent" ] || fail "descarga aunque hay app"
run app "$TMP/claude:" uninstall || fail "uninstall con app"
[ -x "$LIB/ios-agent" ] || fail "uninstall borra el agente de la app"

# La herramienta uv de Python ocupa la ruta: parar sin tocarla.
UVBIN="$TMP/py/.local/bin"
mkdir -p "$UVBIN" && echo python >"$UVBIN/ios-agent"
run py "$TMP/fake:" install && fail "pisa la herramienta de uv"
has "$TMP/py/out" "uv tool uninstall ios-agent"
has "$UVBIN/ios-agent" python
[ ! -e "$TMP/py/claude.log" ] || fail "registra con uv en medio"
run py "$TMP/fake:" uninstall || fail "uninstall con uv"
has "$UVBIN/ios-agent" python

echo "install-mcp: ok"
