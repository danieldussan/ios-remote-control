#!/usr/bin/env bash
# Panel -> agente en Rust (con el panel dentro) -> sidecar de Tauri -> instalador del sistema actual.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
(cd "$ROOT/panel" && bun install --frozen-lockfile && bun run build)
(cd "$ROOT/rust" && cargo build --release --bin ares-connect-agent)
TRIPLE="$(rustc -vV | sed -n 's/^host: //p')"
EXT=""; case "$TRIPLE" in *windows*) EXT=".exe";; esac
mkdir -p "$ROOT/desktop/src-tauri/binaries"
cp "$ROOT/rust/target/release/ares-connect-agent$EXT" "$ROOT/desktop/src-tauri/binaries/ares-connect-agent-$TRIPLE$EXT"
cd "$ROOT/desktop/src-tauri" && cargo tauri build "$@"
