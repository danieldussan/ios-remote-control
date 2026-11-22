import pytest
from fastapi.testclient import TestClient
from starlette.websockets import WebSocketDisconnect

from ios_agent.api import create_app
from ios_agent.auth import COOKIE
from ios_agent.config import ensure_access_key
from ios_agent.remote import PANEL_HTTPS, port_conflicts, serve_enabled
from test_devmode import Script

KEY = "k" * 32


@pytest.fixture(autouse=True)
def cfg_file(tmp_path, monkeypatch):
    monkeypatch.setenv("IOSRC_CONFIG", str(tmp_path / "agent.json"))


def app():
    return create_app(Script(), autostart=False, access_key=KEY)


def test_api_requires_cookie():
    with TestClient(app()) as c:
        assert c.get("/api/status").status_code == 401
        assert c.post("/api/activate").status_code == 401
        assert c.get("/api/remote").status_code == 401


def test_login_sets_cookie_and_wrong_key_rejected():
    with TestClient(app()) as c:
        assert c.post("/api/auth/login", json={"key": "nope"}).status_code == 401
        r = c.post("/api/auth/login", json={"key": KEY})
        assert r.status_code == 200 and COOKIE in r.headers["set-cookie"]
        assert c.get("/api/status").status_code == 200  # el cliente guarda la cookie


def test_key_query_redirects_and_strips_key():
    with TestClient(app(), follow_redirects=False) as c:
        r = c.get("/?key=" + KEY + "&x=1")
        assert r.status_code == 302 and r.headers["location"] == "/?x=1"
        assert COOKIE in r.headers["set-cookie"]
        r = c.get("/?key=wrong")
        assert r.status_code != 302


def test_secure_cookie_behind_https_proxy():
    with TestClient(app(), follow_redirects=False) as c:
        r = c.get("/?key=" + KEY, headers={"x-forwarded-proto": "https"})
        assert "Secure" in r.headers["set-cookie"]


def test_websocket_requires_cookie():
    with TestClient(app()) as c:
        with pytest.raises(WebSocketDisconnect):
            with c.websocket_connect("/ws"):
                pass
        with TestClient(app(), cookies={COOKIE: KEY}) as ok:
            with ok.websocket_connect("/ws") as ws:
                assert ws.receive_json()["stage"] == "starting"


def test_access_key_is_persistent():
    a = ensure_access_key()
    assert len(a) >= 32 and ensure_access_key() == a


def test_serve_enabled_parser():
    st = {"Web": {"h:443": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:8765"}}},
                  "h:8443": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:8766"}}}}}
    assert serve_enabled(st, 8765, 8766)
    assert not serve_enabled(st, 8765, 9999)
    assert not serve_enabled({}, 8765, 8766)


def test_never_uses_443_and_detects_foreign_apps():
    assert PANEL_HTTPS != 443
    st = {"Web": {"h:443": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:8787"}}},
                  f"h:{PANEL_HTTPS}": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:9999"}}}}}
    assert port_conflicts(st, {PANEL_HTTPS: 8765, 8443: 8766}) == [
        f"{PANEL_HTTPS} ya lo usa otra aplicacion (http://127.0.0.1:9999)"]
    assert port_conflicts({"Web": {f"h:{PANEL_HTTPS}": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:8765"}}}}},
                          {PANEL_HTTPS: 8765}) == []
