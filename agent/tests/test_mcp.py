import io

import pytest
from PIL import Image

from ios_agent import screen
from ios_agent.mcp_server import create_server


def png(width, height):
    out = io.BytesIO()
    Image.new("RGB", (width, height), "red").save(out, "PNG")
    return out.getvalue()


class FakePhone:
    def __init__(self):
        self.calls = []

    async def screenshot(self):
        return png(1170, 2532)

    async def tap(self, point):
        self.calls.append(("tap", point))

    async def close(self):
        pass


def test_shrink_limits_long_side_and_keeps_ratio():
    data, size = screen.shrink(png(1170, 2532))
    assert size == (591, 1280)
    assert Image.open(io.BytesIO(data)).size == size


def test_to_hid_maps_image_pixels_to_the_normalised_range():
    assert screen.to_hid((0, 0), (591, 1280)) == (0, 0)
    assert screen.to_hid((591, 1280), (591, 1280)) == (65535, 65535)


def test_to_hid_rejects_points_outside_the_screenshot():
    with pytest.raises(ValueError):
        screen.to_hid((600, 10), (591, 1280))


async def test_tap_needs_a_screenshot_first():
    phone = FakePhone()
    server = create_server(phone)
    with pytest.raises(Exception, match="screenshot"):
        await server.call_tool("tap", {"x": 10, "y": 10})
    assert phone.calls == []


async def test_tap_uses_the_last_screenshot_size():
    phone = FakePhone()
    server = create_server(phone)
    await server.call_tool("screenshot", {})
    await server.call_tool("tap", {"x": 591, "y": 640})
    assert phone.calls == [("tap", (65535, 32768))]
