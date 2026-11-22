import asyncio

import pytest
from fastapi.testclient import TestClient

from ios_agent.api import create_app
from ios_agent.auth import COOKIE

KEY = "k" * 32
from ios_agent.config import Config
from ios_agent.supervisor import Supervisor
from test_devmode import Script


@pytest.fixture(autouse=True)
def cfg_file(tmp_path, monkeypatch):
    monkeypatch.setenv("IOSRC_CONFIG", str(tmp_path / "agent.json"))


def test_config_roundtrip_and_validation():
    assert Config.load().mode == "usb"
    Config(mode="network", host="100.1.1.1", udid="U").save()
    c = Config.load()
    assert (c.mode, c.host, c.port, c.udid) == ("network", "100.1.1.1", 49152, "U")
    with pytest.raises(ValueError):
        Config(mode="network", host="h").validate()  # sin udid
    with pytest.raises(ValueError):
        Config(mode="wifi").validate()


def test_api_connection_requires_pairing_then_saves():
    app = create_app(Script(), autostart=False, access_key=KEY)
    with TestClient(app, cookies={COOKIE: KEY}) as c:
        assert c.get("/api/connection").json()["mode"] == "usb"
        assert c.put("/api/connection", json={"mode": "network", "host": "100.1.1.1"}).status_code == 400
        Config(udid="U", name="iPhone").save()
        r = c.put("/api/connection", json={"mode": "network", "host": "100.1.1.1"})
        assert r.status_code == 200 and r.json()["host"] == "100.1.1.1"
        assert c.put("/api/connection", json={"mode": "usb"}).json()["mode"] == "usb"


async def test_network_unreachable_is_reported(monkeypatch):
    async def closed(host, port, timeout=5):
        return False

    # Sin red real: en Windows un puerto cerrado tarda >2 s en rechazar la conexion.
    monkeypatch.setattr("ios_agent.supervisor._reachable", closed)
    sup = Supervisor(Script())
    cfg = Config(mode="network", host="100.64.0.1", port=49152, udid="U")
    task = asyncio.create_task(sup.run_network(cfg))
    await asyncio.sleep(0.1)
    task.cancel()
    assert sup.snapshot["stage"] == "unreachable" and "100.64.0.1:49152" in sup.snapshot["detail"]


async def test_reachable_helper_true_and_false():
    from ios_agent.supervisor import _reachable

    srv = await asyncio.start_server(lambda r, w: w.close(), "127.0.0.1", 0)
    port = srv.sockets[0].getsockname()[1]
    assert await _reachable("127.0.0.1", port, timeout=5)
    srv.close()
    await srv.wait_closed()
    assert not await _reachable("127.0.0.1", port, timeout=8)
