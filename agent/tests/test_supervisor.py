import asyncio

from fastapi.testclient import TestClient

from ios_agent.api import create_app
from ios_agent.auth import COOKIE

KEY = "k" * 32
from ios_agent.devmode import PollConfig
from ios_agent.supervisor import Supervisor
from test_devmode import Script, dev

FAST = PollConfig(tick=0, accept_every=0, watch_cap=1e9)


async def test_ensure_ready_when_enabled():
    sup = Supervisor(Script(status=[True], detect=[dev("27.2")]), FAST)
    d = await sup.ensure_ready()
    assert d.ios_version == "27.2" and sup.snapshot["state"] == "success"


async def test_ensure_ready_waits_for_activate_then_succeeds():
    b = Script(status=[False, False, True], detect=[dev("27.2")])
    sup = Supervisor(b, FAST)
    sup.request_activate()
    d = await asyncio.wait_for(sup.ensure_ready(), 5)
    assert d.ios_major == 27
    assert "reveal" in b.calls and "enable" in b.calls


async def test_old_ios_reports_unsupported():
    sup = Supervisor(Script(status=[True], detect=[dev("18.1")]), FAST)
    task = asyncio.create_task(sup.ensure_ready())
    await asyncio.sleep(0.05)
    task.cancel()
    assert sup.snapshot["stage"] == "unsupported"


def test_api_status_and_activate():
    app = create_app(Script(status=[False], detect=[dev("27.2")]), autostart=False, access_key=KEY)
    with TestClient(app, cookies={COOKIE: KEY}) as c:
        assert c.get("/api/status").json() == {"stage": "starting"}
        assert c.post("/api/activate").json() == {"ok": True}
        assert c.get("/api/logs").json() == []
        with c.websocket_connect("/ws") as ws:
            assert ws.receive_json()["stage"] == "starting"
