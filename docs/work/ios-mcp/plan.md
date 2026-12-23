# MCP server: AI control of the iPhone

Goal: `ios_agent mcp` (stdio) exposes screenshot, tap, swipe, type, keys, buttons and apps.

- [x] `agent/src/ios_agent/screen.py`: screenshot downscale, image px -> HID 0..65535 (tests first)
- [x] `agent/src/ios_agent/phone.py`: persistent tunnel (USB/network from Config), device actions
- [x] `agent/src/ios_agent/mcp_server.py`: tools; `mcp` subcommand in `__main__.py`
- [x] README (es/en) + `build.sh`
- [x] Verify: `uv run pytest`, then a real MCP client against the iPhone

## Log
- Gestures open their own `touch_session` per call: no screen-sharing stream held between actions.
- Text goes through the pasteboard + Cmd+V: supports accents and ignores the keyboard layout.
- A failed action drops the tunnel and is not retried (a retry could tap twice).
- Opening our own media stream cut the app viewer (measured: video fell to ~1/4). While the app streams, input goes through its serve-web (`viewer.py`); screenshots and app services keep their own tunnel.
- `launch_app` right after `home` is dropped by iOS, so `press_button` waits out the animation.
