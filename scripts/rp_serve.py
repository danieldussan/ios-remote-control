"""Prueba manual: visor serve-web sobre RemotePairing por red (sin USB).

uso (desde agent/):  uv run python ../scripts/rp_serve.py <UDID> <IP-del-iPhone> [puerto=49152] [http=8090]
Requiere haber emparejado antes por USB:  pymobiledevice3 lockdown remotepairing --pair
"""
import asyncio
import logging
import sys

from pymobiledevice3.remote.core_device.screen_stream import ScreenStreamServer
from pymobiledevice3.remote.tunnel_service import create_core_device_tunnel_service_using_remotepairing
from pymobiledevice3.remote.userspace_tunnel import TunnelProvider, UserspaceRsdTunnel

logging.basicConfig(level=logging.INFO)
UDID, HOST = sys.argv[1], sys.argv[2]
PORT = int(sys.argv[3]) if len(sys.argv) > 3 else 49152
HTTP = int(sys.argv[4]) if len(sys.argv) > 4 else 8090


async def provider() -> TunnelProvider:
    svc = await create_core_device_tunnel_service_using_remotepairing(UDID, HOST, PORT, autopair=False, connect_timeout=15)
    return TunnelProvider(svc)


async def main() -> None:
    async with UserspaceRsdTunnel(provider_factory=provider) as rsd:
        print(f"tunnel up via {HOST}:{PORT} -> http://127.0.0.1:{HTTP}", flush=True)
        await ScreenStreamServer(rsd, bind="127.0.0.1", http_port=HTTP, audio_default_on=False).serve()


asyncio.run(main())
