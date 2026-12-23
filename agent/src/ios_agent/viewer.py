"""Entrada a traves del visor de la app en ejecucion.

iOS solo admite toques con un stream de video activo, y abrir uno propio corta el de la app.
Si la app esta transmitiendo, el MCP le envia los eventos a su serve-web y el usuario los ve en vivo.
"""
from __future__ import annotations

import asyncio
import json
import os
import urllib.request
from typing import Any, Optional

from .config import access_key_path

DEFAULT_AGENT_URL = "http://127.0.0.1:8765"


def _request(url: str, cookie: str, body: Optional[dict] = None) -> bytes:
    data = None if body is None else json.dumps(body).encode()
    request = urllib.request.Request(url, data=data, headers={"Cookie": cookie})
    # Todo es local: un proxy del entorno no debe ver la clave ni los eventos.
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    with opener.open(request, timeout=5) as response:
        return response.read()


class Viewer:
    """Mismos metodos de entrada que la sesion directa (ver phone.DirectInput)."""

    def __init__(self, port: int, token: str) -> None:
        self._base = f"http://127.0.0.1:{port}"
        self._cookie = f"iosrc={token}"

    async def _post(self, path: str, body: dict) -> None:
        await asyncio.to_thread(_request, self._base + path, self._cookie, body)

    async def touch(self, kind: str, x: int, y: int) -> None:
        await self._post("/touch", {"type": kind, "x": x, "y": y})

    async def keys(self, usages: tuple[int, ...]) -> None:
        await self._post("/key", {"usages": list(usages)})

    async def button(self, name: str) -> None:
        await self._post("/button", {"name": name})

    async def clipboard(self, text: str) -> None:
        await self._post("/clipboard", {"text": text})


async def find_viewer() -> Optional[Viewer]:
    """El visor de la app, o None si no hay app transmitiendo."""
    url = os.environ.get("IOSRC_AGENT_URL", DEFAULT_AGENT_URL)
    try:
        cookie = f"iosrc_auth={access_key_path().read_text().strip()}"
        status: dict[str, Any] = json.loads(await asyncio.to_thread(_request, f"{url}/api/status", cookie))
        if status.get("stage") != "streaming":
            return None
        return Viewer(status["viewer_port"], status["viewer_token"])
    except (OSError, ValueError, KeyError):
        return None
