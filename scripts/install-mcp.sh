#!/usr/bin/env bash
# Registra el servidor MCP del agente en Claude Code como "iphone". No requiere clonar el repo.
# Uso: install-mcp.sh [install|update|uninstall]
# Usa el agente de la app instalada; si no hay app, lo descarga de la ultima release a ~/.local/bin.
set -euo pipefail

BASE="${IOSRC_RELEASE_URL:-https://github.com/danieldussan/ares-connect-releases/releases/latest/download}"
NAME="iphone"
EXT=""; case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) EXT=".exe" ;; esac
DEST="$HOME/.local/bin/ares-connect-agent$EXT"

die() { echo "$*" >&2; exit 1; }

app_agent() {
  local f
  for f in "$HOME/.local/lib/ares-connect/ares-connect-agent" /usr/local/lib/ares-connect/ares-connect-agent \
    /usr/bin/ares-connect-agent "/Applications/Ares Connect.app/Contents/MacOS/ares-connect-agent" \
    "$HOME/Applications/Ares Connect.app/Contents/MacOS/ares-connect-agent"; do
    if [ -x "$f" ]; then echo "$f"; return; fi
  done
  return 1
}

asset() {
  case "$(uname -s) $(uname -m)" in
    "Linux x86_64") echo ares-connect-agent-x86_64-unknown-linux-gnu ;;
    "Darwin arm64") echo ares-connect-agent-aarch64-apple-darwin ;;
    MINGW*x86_64 | MSYS*x86_64 | CYGWIN*x86_64) echo ares-connect-agent-x86_64-pc-windows-msvc.exe ;;
    *) die "Todavia no hay binario publicado para $(uname -s) $(uname -m)." ;;
  esac
}

sha256() {
  if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | awk '{print $1}'
}

fetch() {
  curl -fsSL "$BASE/$1" -o "$2" || die "No se pudo descargar $BASE/$1 (la release puede no traer todavia el agente)."
}

download() {
  local file tmp want
  file="$(asset)"
  mkdir -p "${DEST%/*}"
  tmp="$(mktemp -d "${DEST%/*}/.ares-connect.XXXXXX")"
  # shellcheck disable=SC2064 # la ruta se fija ahora, no al salir
  trap "rm -r '$tmp'" EXIT
  fetch "$file" "$tmp/$file"
  fetch SHA256SUMS "$tmp/SHA256SUMS"
  want="$(awk -v f="$file" '$2 == f || $2 == "*" f {print $1}' "$tmp/SHA256SUMS")"
  [ -n "$want" ] && [ "$(sha256 "$tmp/$file")" = "$want" ] || die "El SHA-256 de $file no coincide: no se instala."
  chmod 755 "$tmp/$file"
  mv -f "$tmp/$file" "$DEST"
}

register() {
  local bin="$1"
  command -v cygpath >/dev/null && bin="$(cygpath -m "$bin")"
  if ! command -v claude >/dev/null; then
    echo "Claude Code no esta instalado. Pega esto en la configuracion de tu cliente MCP:"
    printf '{ "mcpServers": { "%s": { "command": "%s", "args": ["mcp"] } } }\n' "$NAME" "$bin"
    return
  fi
  claude mcp remove --scope user "$NAME" </dev/null >/dev/null 2>&1 || true
  claude mcp add --scope user "$NAME" -- "$bin" mcp </dev/null
}

# El MCP no hace nada sin sesion: decirlo ahora y no en el primer uso.
sign_in_hint() {
  case "$("$1" account </dev/null 2>/dev/null || true)" in
    *'"state":"signed_out"'*) echo "Falta iniciar sesion: $1 login" ;;
  esac
}

setup() {
  local bin
  if bin="$(app_agent)"; then
    echo "Uso el agente de la app instalada: $bin (se actualiza con la app)."
  else
    download
    bin="$DEST"
  fi
  register "$bin"
  sign_in_hint "$bin"
}

# Todo dentro de una funcion: con `curl | bash` una descarga cortada no ejecuta la mitad.
main() {
  case "${1:-install}" in
    install)
      setup
      echo "Listo. Abre una sesion nueva y revisa con /mcp."
      ;;
    update)
      setup
      echo "Actualizado. Reinicia el servidor desde /mcp."
      ;;
    uninstall)
      if command -v claude >/dev/null; then claude mcp remove --scope user "$NAME" </dev/null || true; fi
      rm -f "$DEST"
      ;;
    *)
      echo "uso: install-mcp.sh [install|update|uninstall]" >&2
      exit 2
      ;;
  esac
}

main "$@"
