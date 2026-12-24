#!/usr/bin/env bash
# Registra el servidor MCP del agente en Claude Code como "iphone". No requiere clonar el repo.
# Uso: install-mcp.sh [install|update|uninstall]
# Usa el agente de la app instalada; si no hay app, lo descarga de la ultima release a ~/.local/bin.
set -euo pipefail

BASE="${IOSRC_RELEASE_URL:-https://github.com/danieldussan/ios-remote-control/releases/latest/download}"
NAME="iphone"
EXT=""; case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) EXT=".exe" ;; esac
DEST="$HOME/.local/bin/ios-agent$EXT"

die() { echo "$*" >&2; exit 1; }

app_agent() {
  local f
  for f in "$HOME/.local/lib/ios-remote-control/ios-agent" /usr/local/lib/ios-remote-control/ios-agent \
    /usr/bin/ios-agent "/Applications/iOS Remote Control.app/Contents/MacOS/ios-agent"; do
    if [ -x "$f" ]; then echo "$f"; return; fi
  done
  return 1
}

# La herramienta uv de la version en Python usa la misma ruta.
held_by_uv() {
  [ -e "$DEST" ] || return 1
  case "$(readlink "$DEST" || true)" in */uv/tools/*) return 0 ;; esac
  command -v uv >/dev/null || return 1
  uv tool list 2>/dev/null | grep '^ios-agent ' >/dev/null
}

asset() {
  case "$(uname -s) $(uname -m)" in
    "Linux x86_64") echo ios-agent-x86_64-unknown-linux-gnu ;;
    "Darwin arm64") echo ios-agent-aarch64-apple-darwin ;;
    MINGW*x86_64 | MSYS*x86_64 | CYGWIN*x86_64) echo ios-agent-x86_64-pc-windows-msvc.exe ;;
    *) die "No hay binario publicado para $(uname -s) $(uname -m). Compilalo: cd rust && cargo build --release" ;;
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
  tmp="$(mktemp -d "${DEST%/*}/.ios-agent.XXXXXX")"
  # shellcheck disable=SC2064 # la ruta se fija ahora, no al salir
  trap "rm -rf '$tmp'" EXIT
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

setup() {
  local bin
  if bin="$(app_agent)"; then
    echo "Uso el agente de la app instalada: $bin (se actualiza con la app)."
  else
    if held_by_uv; then
      die "$DEST es de la herramienta uv de la version en Python. Quitala y repite: uv tool uninstall ios-agent"
    fi
    download
    bin="$DEST"
  fi
  register "$bin"
}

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
    if held_by_uv; then
      echo "$DEST es de uv, no lo toco. Para quitarlo: uv tool uninstall ios-agent"
    else
      rm -f "$DEST"
    fi
    ;;
  *)
    echo "uso: $0 [install|update|uninstall]" >&2
    exit 2
    ;;
esac
