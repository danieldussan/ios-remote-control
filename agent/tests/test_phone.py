import json
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import pytest

from ios_agent.phone import Phone


@pytest.fixture
def app(tmp_path, monkeypatch):
    """Agente y visor falsos en un mismo puerto local."""
    posts = []

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def reply(self, body):
            self.send_response(200)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def do_GET(self):
            assert self.headers["Cookie"] == "iosrc_auth=the-key"
            self.reply(json.dumps({"stage": "streaming", "viewer_port": port, "viewer_token": "tok"}).encode())

        def do_POST(self):
            assert self.headers["Cookie"] == "iosrc=tok"
            posts.append((self.path, json.loads(self.rfile.read(int(self.headers["Content-Length"])))))
            self.reply(b"ok")

    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    port = server.server_port
    threading.Thread(target=server.serve_forever, daemon=True).start()
    (tmp_path / "access.key").write_text("the-key")
    monkeypatch.setenv("IOSRC_CONFIG", str(tmp_path / "agent.json"))
    monkeypatch.setenv("IOSRC_AGENT_URL", f"http://127.0.0.1:{port}")
    yield posts
    server.shutdown()


async def test_input_goes_through_the_running_app_without_opening_a_tunnel(app):
    phone = Phone()
    await phone.swipe((0, 0), (100, 200), 0.02)
    assert [p for p, _ in app] == ["/touch"] * len(app)
    assert app[0][1] == {"type": "contact", "x": 0, "y": 0}
    assert app[-1][1] == {"type": "release", "x": 100, "y": 200}
    assert phone._tunnel is None


async def test_tap_is_a_single_request_so_a_slow_link_cannot_stretch_it(app):
    await Phone().tap((10, 20))
    assert app == [("/touch", {"type": "tap", "x": 10, "y": 20})]


async def test_drag_holds_at_both_ends_before_releasing(app):
    await Phone().swipe((0, 0), (100, 200), 0.02, hold=0.01, hold_end=0.01)
    assert [b["type"] for _, b in app] == ["contact"] * (len(app) - 1) + ["release"]
    assert app[0][1] == app[1][1] == {"type": "contact", "x": 0, "y": 0}
    assert app[-2][1] == {"type": "contact", "x": 100, "y": 200}


async def test_text_is_pasted_after_setting_the_clipboard(app):
    await Phone().type_text("ñandú")
    assert app == [
        ("/clipboard", {"text": "ñandú"}),
        ("/key", {"usages": [0xE3]}),
        ("/key", {"usages": [0xE3, 0x19]}),
        ("/key", {"usages": []}),
    ]
