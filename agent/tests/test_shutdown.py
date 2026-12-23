"""El agente debe terminar al cerrar la app; si no, queda huerfano ocupando el visor."""
import asyncio
import json
import os
import signal
import socket
import subprocess
import sys
import time

import pytest
import websockets


def free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


async def start(tmp_path, **env):
    # Red inalcanzable: el supervisor nunca toca un iPhone real.
    (tmp_path / "agent.json").write_text(json.dumps({"mode": "network", "host": "127.0.0.1", "port": 1, "udid": "U"}))
    (tmp_path / "access.key").write_text("k" * 32)
    port = free_port()
    proc = subprocess.Popen(
        [sys.executable, "-m", "ios_agent", "serve", "--port", str(port)], stdin=subprocess.PIPE,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        env={**os.environ, "IOSRC_CONFIG": str(tmp_path / "agent.json"), **env})
    end = time.monotonic() + 20
    while True:
        try:
            ws = await websockets.connect(f"ws://127.0.0.1:{port}/ws",
                                          additional_headers={"Cookie": "iosrc_auth=" + "k" * 32})
            return proc, ws
        except OSError:
            assert time.monotonic() < end
            await asyncio.sleep(0.2)


async def exits(proc, ws) -> bool:
    try:
        await asyncio.to_thread(proc.wait, 4)  # la app espera 5 s antes de matar
        return True
    except subprocess.TimeoutExpired:
        return False
    finally:
        proc.kill()
        await ws.close()


@pytest.mark.skipif(sys.platform == "win32", reason="SIGTERM es de Unix")
async def test_sigterm_exits_even_with_an_open_panel(tmp_path):
    proc, ws = await start(tmp_path)
    proc.send_signal(signal.SIGTERM)
    assert await exits(proc, ws)


async def test_exits_when_the_desktop_app_closes_its_pipe(tmp_path):
    proc, ws = await start(tmp_path, IOSRC_EXIT_ON_STDIN_EOF="1")
    proc.stdin.close()
    assert await exits(proc, ws)
