"""Servidor HTTP del agente y su apagado."""
from __future__ import annotations

import os
import sys
import threading

import uvicorn

from .api import create_app


def _exit_on_stdin_eof(server: uvicorn.Server) -> None:
    """La app de escritorio deja un pipe en stdin: si ella muere, aunque sea a la fuerza, llega EOF."""
    def watch() -> None:
        while sys.stdin.buffer.read(1024):
            pass
        server.should_exit = True

    threading.Thread(target=watch, daemon=True).start()


def run(port: int) -> None:
    # Sin limite, el WebSocket del panel abierto impide el apagado y la app mata solo al lanzador
    # de PyInstaller, dejando el agente huerfano. Debe ser menor que la espera de la app (5 s).
    server = uvicorn.Server(uvicorn.Config(
        create_app(port=port), host="127.0.0.1", port=port, log_level="info", timeout_graceful_shutdown=2))
    if os.environ.get("IOSRC_EXIT_ON_STDIN_EOF"):
        _exit_on_stdin_eof(server)
    server.run()
