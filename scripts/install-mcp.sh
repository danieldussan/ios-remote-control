#!/usr/bin/env bash
# Instala el servidor MCP como herramienta de uv y lo registra en Claude Code. No requiere clonar el repo.
# Uso: install-mcp.sh [install|update|uninstall]
set -euo pipefail

SOURCE="${IOSRC_SOURCE:-ios-agent[ocr] @ git+https://github.com/danieldussan/ios-remote-control#subdirectory=agent}"
NAME="iphone"

command -v uv >/dev/null || { echo "Falta uv: https://docs.astral.sh/uv/" >&2; exit 1; }

register() {
  local bin
  bin="$(uv tool dir --bin)/ios-agent"
  if ! command -v claude >/dev/null; then
    echo "Claude Code no esta instalado. En tu cliente MCP usa: command=\"$bin\" args=[\"mcp\"]"
    return
  fi
  claude mcp remove --scope user "$NAME" >/dev/null 2>&1 || true
  claude mcp add --scope user "$NAME" -- "$bin" mcp
}

case "${1:-install}" in
  install)
    uv tool install --force "$SOURCE"
    register
    echo "Listo. Abre una sesion nueva y revisa con /mcp."
    ;;
  update)
    uv tool upgrade ios-agent
    echo "Actualizado. Reinicia el servidor desde /mcp."
    ;;
  uninstall)
    if command -v claude >/dev/null; then claude mcp remove --scope user "$NAME" || true; fi
    uv tool uninstall ios-agent
    ;;
  *)
    echo "uso: $0 [install|update|uninstall]" >&2
    exit 2
    ;;
esac
