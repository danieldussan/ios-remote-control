"""Visor (serve-web) sobre un tunel RemotePairing por red (p. ej. IP Tailscale del iPhone).

Proceso aparte: `python -m ios_agent rp-serve --udid U --host H [--port 49152] --http-port N`.
Requiere haber emparejado el iPhone antes por USB (`lockdown remotepairing --pair`).
"""
from __future__ import annotations

import argparse
import asyncio
from functools import partial


async def remotepairing_provider(udid: str, host: str, port: int):
    from pymobiledevice3.remote.tunnel_service import create_core_device_tunnel_service_using_remotepairing
    from pymobiledevice3.remote.userspace_tunnel import TunnelProvider

    svc = await create_core_device_tunnel_service_using_remotepairing(
        udid, host, port, autopair=False, connect_timeout=15)
    return TunnelProvider(svc)


async def run(udid: str, host: str, port: int, http_port: int, bind: str = "127.0.0.1") -> None:
    from pymobiledevice3.remote.core_device.screen_stream import ScreenStreamServer
    from pymobiledevice3.remote.userspace_tunnel import UserspaceRsdTunnel

    async with UserspaceRsdTunnel(provider_factory=partial(remotepairing_provider, udid, host, port)) as rsd:
        print(f"tunnel up via {host}:{port}", flush=True)
        await ScreenStreamServer(rsd, bind=bind, http_port=http_port, audio_default_on=False).serve()


def main(argv: list[str]) -> None:
    ap = argparse.ArgumentParser(prog="rp-serve")
    ap.add_argument("--udid", required=True)
    ap.add_argument("--host", required=True)
    ap.add_argument("--port", type=int, default=49152)
    ap.add_argument("--http-port", type=int, required=True)
    a = ap.parse_args(argv)
    asyncio.run(run(a.udid, a.host, a.port, a.http_port))
