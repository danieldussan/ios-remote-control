"""Capturas para la IA: reduccion y conversion de pixeles de la imagen a coordenadas HID."""
from __future__ import annotations

import io

from PIL import Image

# Una captura nativa (1170x2532) gasta muchos tokens sin aportar precision util.
MAX_SIDE = 1280
HID_MAX = 65535

Size = tuple[int, int]


def shrink(png: bytes) -> tuple[bytes, Size]:
    image = Image.open(io.BytesIO(png)).convert("RGB")
    image.thumbnail((MAX_SIDE, MAX_SIDE))
    out = io.BytesIO()
    image.save(out, "JPEG", quality=80)
    return out.getvalue(), image.size


def to_hid(point: tuple[int, int], size: Size) -> tuple[int, int]:
    (x, y), (width, height) = point, size
    if not (0 <= x <= width and 0 <= y <= height):
        raise ValueError(f"({x}, {y}) esta fuera de la captura de {width}x{height}")
    return round(x * HID_MAX / width), round(y * HID_MAX / height)
