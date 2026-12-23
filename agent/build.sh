#!/usr/bin/env bash
# Compila el agente a un binario unico con el panel dentro.  Uso: ./build.sh
set -euo pipefail
cd "$(dirname "$0")"
(cd ../panel && bun install --frozen-lockfile >/dev/null 2>&1 || bun install >/dev/null; bun run build >/dev/null)
SEP=":"; case "$(uname -s)" in MINGW*|MSYS*|CYGWIN*) SEP=";";; esac
uv run pyinstaller --noconfirm --clean --onefile --name ios-agent \
  --add-data "../panel/build${SEP}panel" \
  --collect-all pymobiledevice3 --collect-all pmd_pytcp --collect-all qh3 --collect-all pyimg4 --collect-all ipsw_parser --copy-metadata pymobiledevice3 \
  --collect-submodules uvicorn --collect-submodules websockets --collect-submodules ios_agent --collect-submodules mcp --copy-metadata mcp \
  --collect-data pykdebugparser \
  entry.py
# El modo USB pasa por la CLI completa de pymobiledevice3, que carga datos que rp-serve no toca.
dist/ios-agent pmd3 developer core-device display serve-web --help >/dev/null
echo "OK: $(pwd)/dist/ios-agent"
