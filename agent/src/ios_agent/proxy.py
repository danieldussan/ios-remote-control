"""Proxy TCP con autenticacion por token delante de serve-web.

serve-web solo acepta Basic auth, y el visor hace fetch() a URLs sin credenciales, asi que
`http://user:pass@host/` no sirve. Aqui: `/?t=TOKEN` -> 302 + cookie; despues cada conexion
nueva debe traer la cookie. Tras autorizar el primer request de una conexion se copian los
bytes tal cual (HTTP chunked, WebSocket y keep-alive funcionan; Host y Origin no se tocan,
que es lo que serve-web valida).
"""
from __future__ import annotations

import asyncio
import hmac
import urllib.parse

COOKIE = "iosrc"
MAX_HEAD = 16 * 1024


def _parse(head: bytes) -> tuple[str, dict[str, str]]:
    lines = head.decode("latin-1").split("\r\n")
    headers = {}
    for ln in lines[1:]:
        k, _, v = ln.partition(":")
        if k:
            headers[k.strip().lower()] = v.strip()
    return lines[0], headers


def _cookie(headers: dict[str, str], name: str) -> str:
    for part in headers.get("cookie", "").split(";"):
        k, _, v = part.strip().partition("=")
        if k == name:
            return v
    return ""


def _reply(w: asyncio.StreamWriter, status: str, extra: str = "") -> None:
    w.write(f"HTTP/1.1 {status}\r\n{extra}Content-Length: 0\r\nConnection: close\r\n\r\n".encode())


class AuthProxy:
    def __init__(self, target_port: int, token: str, host: str = "127.0.0.1", port: int = 0):
        self.target_port, self.token, self.host, self.port = target_port, token, host, port
        self._server: asyncio.AbstractServer | None = None

    async def start(self) -> int:
        self._server = await asyncio.start_server(self._handle, self.host, self.port)
        self.port = self._server.sockets[0].getsockname()[1]
        return self.port

    async def stop(self) -> None:
        if self._server:
            self._server.close()
            await self._server.wait_closed()

    def _ok(self, value: str) -> bool:
        return bool(value) and hmac.compare_digest(value, self.token)

    async def _handle(self, r: asyncio.StreamReader, w: asyncio.StreamWriter) -> None:
        try:
            buf = await asyncio.wait_for(r.readuntil(b"\r\n\r\n"), 10)
        except (asyncio.IncompleteReadError, asyncio.LimitOverrunError, asyncio.TimeoutError, ConnectionError):
            w.close()
            return
        if len(buf) > MAX_HEAD:
            _reply(w, "431 Request Header Fields Too Large")
            w.close()
            return
        line, headers = _parse(buf[:-4])
        parts = line.split(" ")
        target = parts[1] if len(parts) > 1 else "/"
        url = urllib.parse.urlsplit(target)
        query = urllib.parse.parse_qs(url.query)
        if self._ok(_cookie(headers, COOKIE)):
            await self._pipe(buf, r, w)
            return
        if parts[0] == "GET" and self._ok(query.get("t", [""])[0]):
            rest = urllib.parse.urlencode([(k, v) for k, vs in query.items() if k != "t" for v in vs])
            loc = url.path + (f"?{rest}" if rest else "")
            _reply(w, "302 Found",
                   f"Location: {loc}\r\nSet-Cookie: {COOKIE}={self.token}; Path=/; HttpOnly; SameSite=Strict; Max-Age=31536000\r\n")
        else:
            _reply(w, "401 Unauthorized")
        await w.drain()
        w.close()

    async def _pipe(self, head: bytes, r: asyncio.StreamReader, w: asyncio.StreamWriter) -> None:
        try:
            tr, tw = await asyncio.open_connection("127.0.0.1", self.target_port)
        except OSError:
            _reply(w, "502 Bad Gateway")
            w.close()
            return
        tw.write(head)

        async def copy(src: asyncio.StreamReader, dst: asyncio.StreamWriter) -> None:
            try:
                while data := await src.read(65536):
                    dst.write(data)
                    await dst.drain()
            except (ConnectionError, asyncio.CancelledError):
                pass
            finally:
                dst.close()

        await asyncio.gather(copy(r, tw), copy(tr, w))
