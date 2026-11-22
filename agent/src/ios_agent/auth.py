"""Autenticacion del panel por clave + cookie (ASGI puro, cubre HTTP y WebSocket)."""
from __future__ import annotations

import hmac
import urllib.parse
from typing import Callable

COOKIE = "iosrc_auth"
# El panel estatico es publico; lo que controla el iPhone no.
PROTECTED = ("/api", "/ws")
OPEN_PATHS = {"/api/auth/login"}


def headers_of(scope) -> dict[str, str]:
    return {k.decode("latin-1").lower(): v.decode("latin-1") for k, v in scope["headers"]}


def cookie_value(headers: dict[str, str], name: str = COOKIE) -> str:
    for part in headers.get("cookie", "").split(";"):
        k, _, v = part.strip().partition("=")
        if k == name:
            return v
    return ""


def set_cookie_header(key: str, secure: bool) -> str:
    return (f"{COOKIE}={key}; Path=/; HttpOnly; SameSite=Lax; Max-Age=31536000"
            + ("; Secure" if secure else ""))


def is_secure(headers: dict[str, str]) -> bool:
    return headers.get("x-forwarded-proto", "").lower() == "https"


class AuthMiddleware:
    def __init__(self, app, key: Callable[[], str]):
        self.app, self.key = app, key

    def _ok(self, value: str) -> bool:
        return bool(value) and hmac.compare_digest(value, self.key())

    async def __call__(self, scope, receive, send):
        kind = scope["type"]
        if kind not in ("http", "websocket"):
            return await self.app(scope, receive, send)
        path = scope["path"]
        headers = headers_of(scope)

        if kind == "http" and not path.startswith("/api"):
            q = urllib.parse.parse_qs(scope.get("query_string", b"").decode())
            if self._ok(q.get("key", [""])[0]):
                rest = urllib.parse.urlencode([(k, v) for k, vs in q.items() if k != "key" for v in vs])
                loc = path + (f"?{rest}" if rest else "")
                await send({"type": "http.response.start", "status": 302, "headers": [
                    (b"location", loc.encode()),
                    (b"set-cookie", set_cookie_header(self.key(), is_secure(headers)).encode()),
                    (b"content-length", b"0")]})
                await send({"type": "http.response.body", "body": b""})
                return

        protected = path.startswith(PROTECTED) and path not in OPEN_PATHS
        if protected and not self._ok(cookie_value(headers)):
            if kind == "websocket":
                await receive()
                await send({"type": "websocket.close", "code": 4401})
                return
            body = b'{"detail":"unauthorized"}'
            await send({"type": "http.response.start", "status": 401, "headers": [
                (b"content-type", b"application/json"), (b"content-length", str(len(body)).encode())]})
            await send({"type": "http.response.body", "body": body})
            return
        await self.app(scope, receive, send)
