"""Acciones sobre el iPhone por un tunel de usuario que se mantiene abierto entre llamadas."""
from __future__ import annotations

import asyncio
from contextlib import asynccontextmanager
from functools import partial
from typing import Any, AsyncIterator

from .config import Config
from .devmode import BackendError
from .pmd3_backend import Pmd3Backend
from .rpserve import remotepairing_provider
from .viewer import Viewer, find_viewer

Point = tuple[int, int]

BUTTONS = {"home": (0x0C, 0x40), "lock": (0x0C, 0x30), "volume-up": (0x0C, 0xE9), "volume-down": (0x0C, 0xEA)}
# Usos HID de teclado.
KEYS = {"enter": 0x28, "escape": 0x29, "backspace": 0x2A, "tab": 0x2B,
        "right": 0x4F, "left": 0x50, "down": 0x51, "up": 0x52}
KEY_V = 0x19
KEY_COMMAND = 0xE3


class DirectInput:
    """Entrada por una sesion propia, para cuando la app no esta transmitiendo."""

    def __init__(self, rsd: Any, hid: Any) -> None:
        self._rsd, self._hid = rsd, hid
        self._touchscreen: int | None = None
        self._keyboard: int | None = None

    async def touch(self, kind: str, x: int, y: int) -> None:
        from pymobiledevice3.remote.core_device.hid_service import (
            TOUCHSCREEN_STATE_CONTACT, TOUCHSCREEN_STATE_RELEASE)

        if kind == "tap":
            await self.touch("contact", x, y)
            await asyncio.sleep(0.05)
            kind = "release"
        if self._touchscreen is None:
            self._touchscreen = await self._hid.active_touchscreen_service_id()
        state = TOUCHSCREEN_STATE_CONTACT if kind == "contact" else TOUCHSCREEN_STATE_RELEASE
        await self._hid.send_touchscreen(state, x, y, service_id=self._touchscreen)

    async def keys(self, usages: tuple[int, ...]) -> None:
        if self._keyboard is None:
            self._keyboard = await self._hid.create_keyboard_service()
        await self._hid.send_keyboard(self._keyboard, usages)

    async def button(self, name: str) -> None:
        from pymobiledevice3.remote.core_device.hid_service import (
            HID_BUTTON_STATE_DOWN, HID_BUTTON_STATE_UP, IndigoHIDService)

        page, code = BUTTONS[name]
        async with IndigoHIDService(self._rsd) as service:
            await service.send_button(page, code, HID_BUTTON_STATE_DOWN)
            await asyncio.sleep(0.05)
            await service.send_button(page, code, HID_BUTTON_STATE_UP)
            await asyncio.sleep(0.1)

    async def clipboard(self, text: str) -> None:
        from pymobiledevice3.remote.core_device.pasteboard_service import PasteboardService

        async with PasteboardService(self._rsd) as pasteboard:
            await pasteboard.set_text(text)


async def _use_network(cfg: Config) -> bool:
    if cfg.mode != "auto":
        return cfg.mode == "network"
    try:
        return not await Pmd3Backend().present()
    except BackendError:
        return True


class Phone:
    def __init__(self) -> None:
        self._tunnel: Any = None
        self._network = False
        self._lock = asyncio.Lock()
        self._gesture = asyncio.Lock()  # dos gestos a la vez se mezclarian

    async def close(self) -> None:
        tunnel, self._tunnel = self._tunnel, None
        if tunnel:
            await tunnel.aclose()

    @asynccontextmanager
    async def _rsd(self) -> AsyncIterator[Any]:
        from pymobiledevice3.remote.userspace_tunnel import UserspaceRsdTunnel

        async with self._lock:
            try:
                cfg = Config.load()
                network = await _use_network(cfg)
                if self._tunnel is not None and network != self._network:
                    await self.close()  # cambio de cable o de modo
                if self._tunnel is None:
                    factory = (partial(remotepairing_provider, cfg.udid, cfg.host, cfg.port)
                               if network else None)
                    self._network = network
                    self._tunnel = UserspaceRsdTunnel(autopair=False, provider_factory=factory)
                yield await self._tunnel.aopen()
            except Exception:
                # Sin reintento automatico: repetir un toque podria ejecutarlo dos veces.
                await self.close()
                raise

    async def screenshot(self) -> bytes:
        from pymobiledevice3.remote.core_device.screen_capture_service import ScreenCaptureService

        async with self._rsd() as rsd, ScreenCaptureService(rsd) as service:
            display = await service.active_display_unique_id()
            return (await service.capture_screenshot(display))["image"]

    @asynccontextmanager
    async def _input(self) -> AsyncIterator[Viewer | DirectInput]:
        async with self._gesture:
            if viewer := await find_viewer():
                yield viewer
                return
            # iOS descarta toques y teclas si no hay un stream de video activo.
            from pymobiledevice3.remote.core_device.hid_service import touch_session

            async with self._rsd() as rsd, touch_session(rsd) as hid:
                yield DirectInput(rsd, hid)
                await asyncio.sleep(0.1)  # el envio es asincrono: cerrar ya puede perder el ultimo

    async def tap(self, point: Point) -> None:
        # Una sola peticion: si el "soltar" viaja aparte y se retrasa, iOS ve una pulsacion larga.
        async with self._input() as device:
            await device.touch("tap", *point)

    async def swipe(self, start: Point, end: Point, duration: float,
                    hold: float = 0, hold_end: float = 0) -> None:
        await self._touch(start, end, duration, hold, hold_end)

    async def _touch(self, start: Point, end: Point, duration: float,
                     hold: float = 0, hold_end: float = 0) -> None:
        (x1, y1), (x2, y2) = start, end
        steps = max(1, round(duration * 50))
        async with self._input() as device:
            # iOS solo agarra un icono si el dedo se queda quieto antes de moverse.
            if hold:
                await device.touch("contact", x1, y1)
                await asyncio.sleep(hold)
            for i in range(steps + 1):
                t = i / steps
                await device.touch("contact", round(x1 + (x2 - x1) * t), round(y1 + (y2 - y1) * t))
                await asyncio.sleep(duration / steps)
            if hold_end:
                await asyncio.sleep(hold_end)
                await device.touch("contact", x2, y2)
            await device.touch("release", x2, y2)

    async def type_text(self, text: str) -> None:
        # Por portapapeles: admite tildes y no depende de la distribucion de teclado del iPhone.
        async with self._input() as device:
            await device.clipboard(text)
            await self._press(device, (KEY_COMMAND, KEY_V))

    async def press_key(self, name: str, count: int) -> None:
        async with self._input() as device:
            await self._press(device, (KEYS[name],), count)

    async def _press(self, device: Viewer | DirectInput, usages: tuple[int, ...], count: int = 1) -> None:
        for _ in range(count):
            # El modificador va en un informe previo: iOS puede ignorarlo si llega junto a la tecla.
            for i in range(1, len(usages) + 1):
                await device.keys(usages[:i])
                await asyncio.sleep(0.04)
            await device.keys(())
            await asyncio.sleep(0.02)

    async def press_button(self, name: str) -> None:
        async with self._input() as device:
            await device.button(name)
            # iOS descarta un launch_app que llegue durante la animacion del boton.
            await asyncio.sleep(1.0)

    async def list_apps(self) -> list[dict[str, str]]:
        from pymobiledevice3.remote.core_device.app_service import AppServiceService

        async with self._rsd() as rsd, AppServiceService(rsd) as service:
            apps = await service.list_apps(include_hidden_apps=False, include_internal_apps=False)
        return [{"name": a.get("name", ""), "bundle_id": a["bundleIdentifier"]} for a in apps]

    async def get_layout(self) -> list[Any]:
        from pymobiledevice3.services.springboard import SpringBoardServicesService

        async with self._rsd() as rsd, SpringBoardServicesService(rsd) as service:
            return await service.get_icon_state()

    async def set_layout(self, state: list[Any]) -> None:
        from pymobiledevice3.services.springboard import SpringBoardServicesService

        async with self._rsd() as rsd, SpringBoardServicesService(rsd) as service:
            await service.set_icon_state(state)

    async def launch_app(self, bundle_id: str) -> None:
        from pymobiledevice3.remote.core_device.app_service import AppServiceService

        async with self._rsd() as rsd, AppServiceService(rsd) as service:
            # Sin matar la app: se conserva el estado que el usuario tuviera.
            await service.launch_application(bundle_id, kill_existing=False)
