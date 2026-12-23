import asyncio

import pytest

from ios_agent import phone, supervisor
from ios_agent.config import Config
from ios_agent.devmode import BackendError
from ios_agent.supervisor import Supervisor

AUTO = Config(mode="auto", host="100.64.0.1", udid="U")


class Cable:
    plugged = False

    async def present(self):
        return self.plugged


async def test_auto_follows_the_cable(monkeypatch):
    monkeypatch.setattr(supervisor, "USB_POLL", 0.01)
    cable = Cable()
    sup = Supervisor(cable)
    routes = []

    def route(name):
        async def go(*_):
            routes.append(name)
            await asyncio.Event().wait()

        return go

    monkeypatch.setattr(sup, "run_usb", route("usb"))
    monkeypatch.setattr(sup, "run_network", route("network"))
    for plugged in (False, True, False):
        cable.plugged = plugged
        task = asyncio.create_task(sup.run_auto(AUTO))
        await asyncio.sleep(0.05)
        cable.plugged = not plugged
        await asyncio.wait_for(task, 1)  # el cambio de cable termina la ruta
    assert routes == ["network", "usb", "network"]


@pytest.mark.parametrize("mode,plugged,network", [
    ("auto", True, False), ("auto", False, True), ("usb", False, False), ("network", True, True)])
async def test_mcp_picks_the_same_route(monkeypatch, mode, plugged, network):
    async def present(_):
        return plugged

    monkeypatch.setattr(phone.Pmd3Backend, "present", present)
    assert await phone._use_network(Config(mode=mode)) is network


async def test_missing_usbmuxd_means_network(monkeypatch):
    async def broken(_):
        raise BackendError("no usbmuxd")

    monkeypatch.setattr(phone.Pmd3Backend, "present", broken)
    assert await phone._use_network(AUTO)


def test_auto_needs_pairing():
    AUTO.validate()
    with pytest.raises(ValueError):
        Config(mode="auto").validate()
