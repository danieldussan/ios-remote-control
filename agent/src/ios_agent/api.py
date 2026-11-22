from __future__ import annotations

from contextlib import asynccontextmanager

import asyncio
import json
import os
import sys
from dataclasses import asdict
from pathlib import Path

from fastapi import FastAPI, HTTPException, Request, Response, WebSocket, WebSocketDisconnect
from fastapi.staticfiles import StaticFiles
import hmac
import io

import segno
from pydantic import BaseModel

from . import pmd3, remote
from .auth import AuthMiddleware, headers_of, is_secure, set_cookie_header
from .config import DEFAULT_RP_PORT, Config, ensure_access_key
from .devmode import Backend, BackendError
from .supervisor import Supervisor


class ConnectionIn(BaseModel):
    mode: str
    host: str | None = None
    port: int = DEFAULT_RP_PORT


class LoginIn(BaseModel):
    key: str


class PairIn(BaseModel):
    host: str | None = None
    port: int = DEFAULT_RP_PORT


async def _tailscale_ios_peers() -> list[dict]:
    try:
        proc = await asyncio.create_subprocess_exec(
            "tailscale", "status", "--json",
            stdout=asyncio.subprocess.PIPE, stderr=asyncio.subprocess.DEVNULL)
        out, _ = await asyncio.wait_for(proc.communicate(), 10)
        peers = json.loads(out).get("Peer", {}).values()
    except (OSError, ValueError, asyncio.TimeoutError):
        return []
    return [{"name": p.get("HostName"), "ip": (p.get("TailscaleIPs") or [None])[0], "online": p.get("Online")}
            for p in peers if p.get("OS", "").lower() == "ios"]


def panel_dir() -> Path | None:
    """Panel web compilado: IOSRC_PANEL, junto al binario congelado, o ../panel/build en el repo."""
    cands = []
    if env := os.environ.get("IOSRC_PANEL"):
        cands.append(Path(env))
    if getattr(sys, "frozen", False):
        cands.append(Path(getattr(sys, "_MEIPASS", Path(sys.executable).parent)) / "panel")
    cands.append(Path(__file__).resolve().parents[3] / "panel" / "build")
    return next((c for c in cands if (c / "index.html").exists()), None)


def create_app(backend: Backend | None = None, autostart: bool = True,
               access_key: str | None = None, port: int = 8765) -> FastAPI:
    key = access_key or ensure_access_key()
    if backend is None:
        from .pmd3_backend import Pmd3Backend
        backend = Pmd3Backend()

    @asynccontextmanager
    async def lifespan(app: FastAPI):
        sup = Supervisor(backend)
        app.state.sup = sup
        if autostart:
            sup.start()
        yield
        await sup.stop()

    app = FastAPI(title="ios-agent", lifespan=lifespan)
    app.add_middleware(AuthMiddleware, key=lambda: key)

    @app.post("/api/auth/login")
    async def login(body: LoginIn, request: Request, response: Response):
        if not hmac.compare_digest(body.key, key):
            raise HTTPException(401, "clave incorrecta")
        response.headers["set-cookie"] = set_cookie_header(key, is_secure(headers_of(request.scope)))
        return {"ok": True}

    @app.get("/api/auth/check")
    async def auth_check():
        return {"ok": True}

    async def remote_info() -> dict:
        me = await remote.tailscale_self()
        vport = Config.load().viewer_port
        info = {"tailscale": me, "viewer_port": vport, "viewer_https_port": remote.VIEWER_HTTPS,
                "operator_hint": remote.OPERATOR_HINT}
        if me:
            info["enabled"] = await remote.is_enabled(port, vport)
            info["panel_url"] = f"https://{me['dns_name']}" + ("" if remote.PANEL_HTTPS == 443 else f":{remote.PANEL_HTTPS}")
        else:
            info["enabled"] = False
        return info

    @app.get("/api/remote")
    async def remote_get():
        return {**await remote_info(), "key": key}

    @app.post("/api/remote/enable")
    async def remote_enable():
        ok, msg = await remote.enable(port, Config.load().viewer_port)
        if not ok:
            raise HTTPException(500, msg)
        return {**await remote_info(), "key": key}

    @app.post("/api/remote/disable")
    async def remote_disable():
        ok, msg = await remote.disable()
        if not ok:
            raise HTTPException(500, msg)
        return {**await remote_info(), "key": key}

    @app.get("/api/remote/qr")
    async def remote_qr():
        info = await remote_info()
        if not info.get("panel_url"):
            raise HTTPException(409, "tailscale no disponible")
        buf = io.BytesIO()
        segno.make(f"{info['panel_url']}/?key={key}", error="m").save(
            buf, kind="svg", scale=6, border=2, dark="#0d1017", light="#ffffff")
        return Response(buf.getvalue(), media_type="image/svg+xml")

    @app.get("/api/status")
    async def status():
        return app.state.sup.snapshot

    @app.get("/api/logs")
    async def logs():
        return list(app.state.sup.logs)

    @app.post("/api/activate")
    async def activate():
        app.state.sup.request_activate()
        return {"ok": True}

    @app.post("/api/restart")
    async def restart():
        await app.state.sup.restart_stream()
        return {"ok": True}

    @app.get("/api/connection")
    async def get_connection():
        return asdict(Config.load())

    @app.put("/api/connection")
    async def put_connection(body: ConnectionIn):
        cur = Config.load()
        new = Config(mode=body.mode, host=body.host or cur.host, port=body.port,
                     udid=cur.udid, name=cur.name)
        try:
            new.validate()
        except ValueError as e:
            raise HTTPException(400, str(e))
        new.save()
        await app.state.sup.apply_config()
        return asdict(new)

    @app.get("/api/tailscale/peers")
    async def ts_peers():
        return await _tailscale_ios_peers()

    @app.post("/api/pair-network")
    async def pair_network(body: PairIn):
        """Empareja por USB (sin dialogo) para poder conectar despues por red."""
        try:
            dev = await backend.detect()
        except BackendError as e:
            raise HTTPException(409, f"conecta el iPhone por USB: {e}")
        proc = await asyncio.create_subprocess_exec(
            *pmd3.argv("lockdown", "remotepairing", "--pair"),
            stdout=asyncio.subprocess.PIPE, stderr=asyncio.subprocess.STDOUT)
        out, _ = await proc.communicate()
        if proc.returncode != 0:
            raise HTTPException(500, out.decode(errors="replace")[-400:])
        cfg = Config.load()
        cfg.udid, cfg.name = dev.udid, dev.name
        cfg.host = body.host or cfg.host
        cfg.port = body.port
        cfg.save()
        return asdict(cfg)

    @app.websocket("/ws")
    async def ws(sock: WebSocket):
        await sock.accept()
        q = app.state.sup.subscribe()
        try:
            while True:
                await sock.send_json(await q.get())
        except WebSocketDisconnect:
            pass
        finally:
            app.state.sup.unsubscribe(q)

    if (pd := panel_dir()) is not None:
        app.mount("/", StaticFiles(directory=pd, html=True), name="panel")

    return app
