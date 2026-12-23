"""Backend real sobre pymobiledevice3 (usbmux + lockdown + AMFI)."""

from __future__ import annotations

import asyncio

from pymobiledevice3 import exceptions as ex
from pymobiledevice3.lockdown import create_using_usbmux
from pymobiledevice3.services.amfi import AmfiService
from pymobiledevice3.usbmux import list_devices

from .devmode import (
    BackendError,
    DeviceInfo,
    Locked,
    NoDevice,
    NotTrusted,
    NoUsbmuxd,
    PasscodeSet,
)

TIMEOUT = 10.0


def _map(e: Exception) -> BackendError:
    if isinstance(e, BackendError):
        return e
    if isinstance(e, ex.DeviceHasPasscodeSetError):
        return PasscodeSet(str(e))
    if isinstance(e, ex.ConnectionFailedToUsbmuxdError):
        return NoUsbmuxd(str(e))
    if isinstance(e, (ex.NoDeviceConnectedError, ex.DeviceNotFoundError)):
        return NoDevice(str(e))
    if isinstance(e, (ex.PasswordRequiredError, ex.PasscodeRequiredError)):
        return Locked(str(e))
    if isinstance(
        e,
        (
            ex.NotPairedError,
            ex.PairingError,
            ex.NotTrustedError,
            ex.UserDeniedPairingError,
        ),
    ):
        return NotTrusted(str(e))
    msg = str(e).lower()
    if "passwordprotected" in msg or "password" in msg:
        return Locked(str(e))
    if any(k in msg for k in ("pairing", "pairrecord", "trust", "locked")):
        return NotTrusted(str(e))
    return BackendError(str(e))


async def _lockdown():
    # Conexion nueva por llamada: el telefono tira las sesiones al reiniciar.
    try:
        return await create_using_usbmux(autopair=False)
    except Exception as e:  # noqa: BLE001
        raise _map(e) from e


async def _guard(coro):
    try:
        return await asyncio.wait_for(coro, TIMEOUT)
    except asyncio.TimeoutError as e:
        raise BackendError("timeout") from e
    except BackendError:
        raise
    except Exception as e:  # noqa: BLE001
        raise _map(e) from e


class Pmd3Backend:
    async def present(self) -> bool:
        # Solo cable: usbmuxd tambien puede listar equipos por Wi-Fi.
        return any(d.is_usb for d in await _guard(list_devices()))

    async def detect(self) -> DeviceInfo:
        async def go():
            ld = await _lockdown()
            v = ld.all_values
            return DeviceInfo(
                name=v.get("DeviceName", ""),
                product_type=v.get("ProductType", ""),
                ios_version=v.get("ProductVersion", ""),
                udid=v.get("UniqueDeviceID", ""),
            )

        return await _guard(go())

    async def status(self) -> bool:
        async def go():
            return bool(await (await _lockdown()).get_developer_mode_status())

        return await _guard(go())

    async def reveal(self) -> None:
        async def go():
            await AmfiService(await _lockdown()).reveal_developer_mode_option_in_ui()

        await _guard(go())

    async def enable(self) -> None:
        async def go():
            # sin post-restart: el asistente observa el reinicio y confirma por su cuenta
            await AmfiService(await _lockdown()).enable_developer_mode(
                enable_post_restart=False
            )

        await _guard(go())

    async def accept(self) -> None:
        async def go():
            await AmfiService(await _lockdown()).enable_developer_mode_post_restart()

        await _guard(go())
