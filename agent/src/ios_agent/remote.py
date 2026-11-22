"""Acceso remoto: publica el panel y el visor por HTTPS dentro de la tailnet (tailscale serve)."""
from __future__ import annotations

import asyncio
import json
from typing import Any

# Nunca el 443: otras apps (p. ej. Collie) publican ahi su puerta de entrada.
PANEL_HTTPS = 8444
VIEWER_HTTPS = 8443


async def _run(*args: str, timeout: float = 20) -> tuple[int, str]:
    try:
        proc = await asyncio.create_subprocess_exec(
            *args, stdout=asyncio.subprocess.PIPE, stderr=asyncio.subprocess.STDOUT)
        out, _ = await asyncio.wait_for(proc.communicate(), timeout)
        return proc.returncode or 0, out.decode(errors="replace").strip()
    except FileNotFoundError:
        return 127, "tailscale no esta instalado"
    except asyncio.TimeoutError:
        return 124, "tailscale no respondio"


async def tailscale_self() -> dict[str, Any] | None:
    code, out = await _run("tailscale", "status", "--json", timeout=10)
    if code != 0:
        return None
    try:
        me = json.loads(out)["Self"]
    except (ValueError, KeyError):
        return None
    return {"dns_name": me.get("DNSName", "").rstrip("."), "ip": (me.get("TailscaleIPs") or [None])[0]}


def serve_enabled(status_json: dict, panel_port: int, viewer_port: int) -> bool:
    """True si tailscale serve ya apunta a nuestros dos puertos locales."""
    targets = set()
    for web in (status_json.get("Web") or {}).values():
        for h in (web.get("Handlers") or {}).values():
            if p := h.get("Proxy"):
                targets.add(p.rstrip("/"))
    return {f"http://127.0.0.1:{panel_port}", f"http://127.0.0.1:{viewer_port}"} <= targets


async def is_enabled(panel_port: int, viewer_port: int) -> bool:
    code, out = await _run("tailscale", "serve", "status", "--json", timeout=10)
    if code != 0:
        return False
    try:
        return serve_enabled(json.loads(out or "{}"), panel_port, viewer_port)
    except ValueError:
        return False


OPERATOR_HINT = "sudo tailscale set --operator=$USER"


def port_conflicts(status_json: dict, wanted: dict[int, int]) -> list[str]:
    """Puertos HTTPS ya publicados por OTRA aplicacion (proxy distinto del nuestro)."""
    out = []
    for hostport, web in (status_json.get("Web") or {}).items():
        https = int(hostport.rsplit(":", 1)[-1]) if ":" in hostport else 443
        if https not in wanted:
            continue
        ours = f"http://127.0.0.1:{wanted[https]}"
        for h in (web.get("Handlers") or {}).values():
            p = (h.get("Proxy") or "").rstrip("/")
            if p and p != ours:
                out.append(f"{https} ya lo usa otra aplicacion ({p})")
    return out


async def enable(panel_port: int, viewer_port: int) -> tuple[bool, str]:
    code, out = await _run("tailscale", "serve", "status", "--json", timeout=10)
    if code == 0:
        try:
            clash = port_conflicts(json.loads(out or "{}"), {PANEL_HTTPS: panel_port, VIEWER_HTTPS: viewer_port})
        except ValueError:
            clash = []
        if clash:
            return False, "No se toca: " + "; ".join(clash)
    for https, port in ((PANEL_HTTPS, panel_port), (VIEWER_HTTPS, viewer_port)):
        code, out = await _run("tailscale", "serve", "--bg", f"--https={https}", f"http://127.0.0.1:{port}")
        if code != 0:
            return False, out
    return True, ""


async def disable() -> tuple[bool, str]:
    msgs = []
    for https in (PANEL_HTTPS, VIEWER_HTTPS):
        code, out = await _run("tailscale", "serve", f"--https={https}", "off")
        if code != 0:
            msgs.append(out)
    return not msgs, "\n".join(msgs)
