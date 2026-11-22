import asyncio

from ios_agent.proxy import AuthProxy


async def backend(r, w):
    head = await r.readuntil(b"\r\n\r\n")
    w.write(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
    await w.drain()
    w.close()


async def get(port, path, cookie=""):
    r, w = await asyncio.open_connection("127.0.0.1", port)
    h = f"GET {path} HTTP/1.1\r\nHost: x\r\n" + (f"Cookie: {cookie}\r\n" if cookie else "") + "\r\n"
    w.write(h.encode())
    data = await r.read()
    w.close()
    return data.decode()


async def test_auth_flow():
    srv = await asyncio.start_server(backend, "127.0.0.1", 0)
    tport = srv.sockets[0].getsockname()[1]
    p = AuthProxy(tport, "TOK")
    port = await p.start()
    try:
        assert (await get(port, "/")).startswith("HTTP/1.1 401")
        assert (await get(port, "/?t=bad")).startswith("HTTP/1.1 401")
        redir = await get(port, "/a?t=TOK&x=1")
        assert redir.startswith("HTTP/1.1 302") and "Location: /a?x=1" in redir and "iosrc=TOK" in redir
        assert (await get(port, "/", "iosrc=TOK")).endswith("ok")
        assert (await get(port, "/", "iosrc=nope")).startswith("HTTP/1.1 401")
    finally:
        await p.stop()
        srv.close()
