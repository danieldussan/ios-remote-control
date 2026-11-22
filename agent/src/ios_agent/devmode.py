"""Asistente de modo desarrollador (puerto de ios-dev-mode, Rust, a pymobiledevice3).

El iPhone nunca se reinicia solo y tras reiniciar exige el codigo una vez, asi que el
asistente observa el telefono y emite estados; la UI le dice al usuario que hacer.
"""

from __future__ import annotations

import time
from dataclasses import dataclass
from enum import Enum
from typing import AsyncIterator, Optional, Protocol

import asyncio


class BackendError(Exception):
    pass


class NoUsbmuxd(BackendError):
    pass


class NoDevice(BackendError):
    pass


class NotTrusted(BackendError):
    pass


class Locked(BackendError):
    pass


class PasscodeSet(BackendError):
    """AMFI no puede activar el modo con codigo puesto: hay que hacerlo en Ajustes."""


@dataclass(frozen=True)
class DeviceInfo:
    name: str
    product_type: str
    ios_version: str
    udid: str

    @property
    def ios_major(self) -> int:
        try:
            return int(self.ios_version.split(".")[0])
        except ValueError:
            return 0


class State(str, Enum):
    NO_USBMUXD = "no_usbmuxd"
    NO_DEVICE = "no_device"
    NOT_TRUSTED = "not_trusted"
    NOT_NEEDED = "not_needed"  # iOS < 16
    READY = "ready"  # modo desarrollador apagado
    WORKING = "working"
    WAITING = "waiting"
    SUCCESS = "success"
    ERROR = "error"


class Phase(str, Enum):
    SETTINGS = "settings"  # usuario debe activarlo en Ajustes y reiniciar
    REBOOTING = "rebooting"
    LOCKED = "locked"  # volvio pero bloqueado
    CONFIRM = "confirm"  # muestra el dialogo "Activar"


@dataclass(frozen=True)
class Event:
    state: State
    phase: Optional[Phase] = None
    device: Optional[DeviceInfo] = None
    detail: str = ""


class Backend(Protocol):
    async def present(self) -> bool: ...
    async def detect(self) -> DeviceInfo: ...
    async def status(self) -> bool: ...
    async def reveal(self) -> None: ...
    async def enable(self) -> None: ...
    async def accept(self) -> None: ...


@dataclass
class PollConfig:
    tick: float = 2.0
    accept_every: float = 10.0
    watch_cap: float = 15 * 60


class DevModeWizard:
    def __init__(
        self, backend: Backend, cfg: PollConfig | None = None, clock=time.monotonic
    ):
        self.b = backend
        self.cfg = cfg or PollConfig()
        self.clock = clock

    async def check(self) -> AsyncIterator[Event]:
        """detect + status. Si esta bloqueado (siempre tras reiniciar) reintenta cada tick."""
        yield Event(State.WORKING, detail="detect")
        end = self.clock() + self.cfg.watch_cap
        last: Optional[State] = None
        while True:
            try:
                dev = await self.b.detect()
                if 1 <= dev.ios_major < 16:
                    yield Event(State.NOT_NEEDED, device=dev)
                    return
                on = await self.b.status()
                yield Event(State.SUCCESS if on else State.READY, device=dev)
                return
            except Locked:
                yield Event(State.WAITING, Phase.LOCKED)
                last = None
            except (NoUsbmuxd, NoDevice) as e:
                st = State.NO_USBMUXD if isinstance(e, NoUsbmuxd) else State.NO_DEVICE
                if last != st:
                    yield Event(st)
                    last = st
            except NotTrusted as e:
                yield Event(State.NOT_TRUSTED, detail=str(e))
                return
            except BackendError as e:
                yield Event(State.ERROR, detail=str(e))
                return
            if self.clock() >= end:
                yield Event(State.ERROR, detail="watch_timeout")
                return
            await asyncio.sleep(self.cfg.tick)

    async def activate(self) -> AsyncIterator[Event]:
        """reveal (+ enable) y despues observa hasta que el modo quede activo."""
        yield Event(State.WORKING, detail="reveal")
        try:
            await self.b.reveal()
        except NoDevice:
            yield Event(State.NO_DEVICE)
            return
        except BackendError as e:
            yield Event(State.WORKING, detail=f"reveal: {e}")
        else:
            yield Event(State.WORKING, detail="enable")
            try:
                await self.b.enable()
            except NoDevice:
                yield Event(State.NO_DEVICE)
                return
            except PasscodeSet:
                yield Event(
                    State.WORKING, detail="enable: passcode set, manual in Settings"
                )
            except BackendError as e:
                # enable puede cortar la conexion al reiniciar: se sigue observando
                yield Event(State.WORKING, detail=f"enable: {e}")
        async for ev in self.watch():
            yield ev

    async def watch(self, force: bool = False) -> AsyncIterator[Event]:
        end = self.clock() + self.cfg.watch_cap
        phase = Phase.SETTINGS
        yield Event(State.WAITING, phase)
        gone = False
        last_accept: Optional[float] = None
        while True:
            if force:
                try:
                    await self.b.detect()
                except BackendError:
                    pass
            nxt = phase
            try:
                if not await self.b.present():
                    raise NoDevice()
                if await self.b.status():
                    yield Event(State.SUCCESS)
                    return
                nxt = Phase.CONFIRM if (gone or force) else Phase.SETTINGS
                due = (
                    last_accept is None
                    or self.clock() - last_accept >= self.cfg.accept_every
                )
                if nxt == Phase.CONFIRM and (force or due):
                    last_accept = self.clock()
                    try:
                        await self.b.accept()
                    except BackendError:
                        pass
            except (NoDevice, NoUsbmuxd):
                gone = True
                nxt = Phase.REBOOTING
            except Locked:
                nxt = Phase.LOCKED
            except BackendError:
                pass
            if nxt != phase:
                phase = nxt
                yield Event(State.WAITING, phase)
            force = False
            if self.clock() >= end:
                yield Event(State.ERROR, detail="watch_timeout")
                return
            await asyncio.sleep(self.cfg.tick)
