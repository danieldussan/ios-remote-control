#!/usr/bin/env bash
# Agente (PyInstaller) -> sidecar de Tauri -> instalador del sistema actual.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
"$ROOT/agent/build.sh"
TRIPLE="$(rustc -vV | sed -n 's/^host: //p')"
EXT=""; case "$TRIPLE" in *windows*) EXT=".exe";; esac
mkdir -p "$ROOT/desktop/src-tauri/binaries"
cp "$ROOT/agent/dist/ios-agent$EXT" "$ROOT/desktop/src-tauri/binaries/ios-agent-$TRIPLE$EXT"
cd "$ROOT/desktop/src-tauri" && cargo tauri build "$@"
