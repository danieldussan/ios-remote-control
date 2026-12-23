"""Orquesta: modo desarrollador -> DDI montada -> serve-web, con reconexion."""
from __future__ import annotations

import asyncio
import secrets
import socket
import sys
from collections import deque
from typing import Any, Optional

from . import pmd3
from .proxy import AuthProxy
from .config import Config
from .devmode import Backend, DevModeWizard, DeviceInfo, PollConfig, State

MIN_IOS = 27  # serve-web solo existe en iOS 27+
USB_POLL = 3.0  # s entre comprobaciones del cable en modo auto


def free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


class Supervisor:
    def __init__(self, backend: Backend, cfg: PollConfig | None = None):
        self.backend = backend
        self.wizard = DevModeWizard(backend, cfg)
        self.snapshot: dict[str, Any] = {"stage": "starting"}
        self.logs: deque[str] = deque(maxlen=200)
        self._subs: set[asyncio.Queue] = set()
        self._activate = asyncio.Event()
        self._proc: Optional[asyncio.subprocess.Process] = None
        self._task: Optional[asyncio.Task] = None

    # --- publicacion ---
    def publish(self, **kw: Any) -> None:
        self.snapshot = {**kw}
        for q in list(self._subs):
            q.put_nowait(self.snapshot)

    def subscribe(self) -> asyncio.Queue:
        q: asyncio.Queue = asyncio.Queue()
        q.put_nowait(self.snapshot)
        self._subs.add(q)
        return q

    def unsubscribe(self, q: asyncio.Queue) -> None:
        self._subs.discard(q)

    def _log(self, line: str) -> None:
        self.logs.append(line)

    # --- control ---
    def start(self) -> None:
        self._task = asyncio.create_task(self.run())

    async def stop(self) -> None:
        if self._task:
            self._task.cancel()
            await asyncio.gather(self._task, return_exceptions=True)
        await self._kill()

    async def apply_config(self) -> None:
        """Reinicia el flujo tras cambiar de modo de conexion."""
        if self._task:
            self._task.cancel()
            await asyncio.gather(self._task, return_exceptions=True)
        await self._kill()
        self.start()

    def request_activate(self) -> None:
        self._activate.set()

    async def restart_stream(self) -> None:
        await self._kill()

    # --- flujo ---
    async def run(self) -> None:
        while True:
            try:
                cfg = Config.load()
                if cfg.mode == "auto":
                    await self.run_auto(cfg)
                elif cfg.mode == "network":
                    await self.run_network(cfg)
                else:
                    await self.run_usb()
            except asyncio.CancelledError:
                raise
            except Exception as e:  # noqa: BLE001
                self.publish(stage="error", detail=str(e))
                await asyncio.sleep(3)

    async def run_usb(self) -> None:
        dev = await self.ensure_ready()
        await self.mount(dev)
        await self.stream(dev, pmd3.argv(*self._usb_args()))

    async def run_auto(self, cfg: Config) -> None:
        """USB si hay cable, si no red; al enchufar o desenchufar se cambia de ruta."""
        usb = await self._usb_present()
        route = asyncio.create_task(self.run_usb() if usb else self.run_network(cfg))
        flip = asyncio.create_task(self._wait_usb_change(usb))
        try:
            done, _ = await asyncio.wait({route, flip}, return_when=asyncio.FIRST_COMPLETED)
            if route in done:
                route.result()
        finally:
            route.cancel()
            flip.cancel()
            await asyncio.gather(route, flip, return_exceptions=True)

    async def _usb_present(self) -> bool:
        try:
            return await self.backend.present()
        except Exception:  # noqa: BLE001  (sin usbmuxd: se usa la red)
            return False

    async def _wait_usb_change(self, usb: bool) -> None:
        changes = 0
        while changes < 2:  # dos lecturas seguidas: un fallo suelto no tira el visor
            await asyncio.sleep(USB_POLL)
            changes = changes + 1 if await self._usb_present() != usb else 0

    async def ensure_ready(self) -> DeviceInfo:
        while True:
            last = None
            async for ev in self.wizard.check():
                last = ev
                self.publish(stage="devmode", state=ev.state.value,
                             phase=ev.phase.value if ev.phase else None,
                             device=_dev(ev.device), detail=ev.detail)
            if last is None or last.state in (State.NOT_TRUSTED, State.ERROR, State.NOT_NEEDED):
                await asyncio.sleep(3)
                continue
            if last.state == State.SUCCESS:
                if last.device and last.device.ios_major < MIN_IOS:
                    self.publish(stage="unsupported", device=_dev(last.device),
                                 detail=f"iOS {last.device.ios_version}: se requiere iOS {MIN_IOS}+")
                    await asyncio.sleep(5)
                    continue
                return last.device
            if last.state == State.READY:  # modo desarrollador apagado
                try:
                    await asyncio.wait_for(self._activate.wait(), 3)
                except asyncio.TimeoutError:
                    continue
                self._activate.clear()
                async for ev in self.wizard.activate():
                    self.publish(stage="devmode", state=ev.state.value,
                                 phase=ev.phase.value if ev.phase else None,
                                 device=_dev(last.device), detail=ev.detail)

    async def mount(self, dev: DeviceInfo) -> None:
        self.publish(stage="mounting", device=_dev(dev))
        proc = await asyncio.create_subprocess_exec(
            *pmd3.argv("mounter", "auto-mount"),
            stdout=asyncio.subprocess.PIPE, stderr=asyncio.subprocess.STDOUT)
        out, _ = await proc.communicate()
        for line in out.decode(errors="replace").splitlines():
            self._log(line)
        if proc.returncode != 0:
            raise RuntimeError("auto-mount fallo: " + (self.logs[-1] if self.logs else ""))

    def _usb_args(self) -> list[str]:
        args = ["developer", "core-device", "display", "serve-web", "--userspace", "--bind", "127.0.0.1"]
        if sys.platform != "darwin":
            args.append("--no-audio")  # AAC-ELD solo se decodifica en macOS
        return args

    async def run_network(self, cfg: Config) -> None:
        dev = DeviceInfo(cfg.name or "iPhone (red)", "", "", cfg.udid or "")
        self.publish(stage="connecting", mode="network", device=_dev(dev), detail=f"{cfg.host}:{cfg.port}")
        if not await _reachable(cfg.host, cfg.port):
            self.publish(stage="unreachable", mode="network", device=_dev(dev),
                         detail=f"{cfg.host}:{cfg.port} no responde (iPhone apagado, sin Tailscale o puerto distinto)")
            await asyncio.sleep(5)
            return
        from .pmd3 import agent_argv
        await self.stream(dev, agent_argv("rp-serve", "--udid", cfg.udid, "--host", cfg.host,
                                          "--port", str(cfg.port)), http_flag="--http-port", mode="network")

    async def stream(self, dev: DeviceInfo, base_argv: list[str], http_flag: str = "--http-port",
                     mode: str = "usb") -> None:
        proxy: Optional[AuthProxy] = None
        port, token = free_port(), secrets.token_urlsafe(24)
        argv = [*base_argv, http_flag, str(port)]
        self.publish(stage="starting_viewer", mode=mode, device=_dev(dev))
        self._proc = await asyncio.create_subprocess_exec(
            *argv, stdout=asyncio.subprocess.PIPE, stderr=asyncio.subprocess.STDOUT)
        pump = asyncio.create_task(self._pump(self._proc))
        try:
            if not await self._wait_port(port, self._proc):
                raise RuntimeError("serve-web no arranco: " + (self.logs[-1] if self.logs else ""))
            want = Config.load().viewer_port
            try:
                proxy = AuthProxy(port, token, port=want)
                proxy_port = await proxy.start()
            except OSError:  # puerto fijo ocupado: uno libre (el acceso remoto no funcionara)
                proxy = AuthProxy(port, token)
                proxy_port = await proxy.start()
            self.publish(stage="streaming", mode=mode, device=_dev(dev), port=proxy_port,
                         viewer_port=proxy_port, viewer_token=token,
                         viewer_url=f"http://127.0.0.1:{proxy_port}/?t={token}")
            watchdog = asyncio.create_task(self._watch_device() if mode == "usb" else _never())
            try:
                await self._proc.wait()
            finally:
                watchdog.cancel()
        finally:
            pump.cancel()
            if proxy:
                await proxy.stop()
            await self._kill()
        self.publish(stage="reconnecting", detail="el visor se detuvo")
        await asyncio.sleep(2)

    async def _pump(self, proc: asyncio.subprocess.Process) -> None:
        assert proc.stdout
        async for raw in proc.stdout:
            self._log(raw.decode(errors="replace").rstrip())

    async def _wait_port(self, port: int, proc: asyncio.subprocess.Process, timeout: float = 60) -> bool:
        loop = asyncio.get_running_loop()
        end = loop.time() + timeout
        while loop.time() < end and proc.returncode is None:
            try:
                _, w = await asyncio.open_connection("127.0.0.1", port)
                w.close()
                return True
            except OSError:
                await asyncio.sleep(0.5)
        return False

    async def _watch_device(self) -> None:
        gone = 0
        while True:
            await asyncio.sleep(3)
            try:
                gone = 0 if await self.backend.present() else gone + 1
            except Exception:  # noqa: BLE001
                gone += 1
            if gone >= 2:
                self._log("iPhone desconectado: deteniendo visor")
                await self._kill()
                return

    async def _kill(self) -> None:
        p, self._proc = self._proc, None
        if p and p.returncode is None:
            p.terminate()
            try:
                await asyncio.wait_for(p.wait(), 5)
            except asyncio.TimeoutError:
                p.kill()


async def _reachable(host: str, port: int, timeout: float = 5) -> bool:
    try:
        _, w = await asyncio.wait_for(asyncio.open_connection(host, port), timeout)
        w.close()
        return True
    except (OSError, asyncio.TimeoutError):
        return False


async def _never() -> None:
    await asyncio.Event().wait()


def _dev(d: Optional[DeviceInfo]) -> Optional[dict]:
    return None if d is None else {"name": d.name, "model": d.product_type,
                                   "ios": d.ios_version, "udid": d.udid}
