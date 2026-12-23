"""Lee las casillas de la pantalla de inicio con OCR y arrastra los iconos de vuelta a la suya."""
from __future__ import annotations

import asyncio
import io
from functools import cache
from typing import Any

from PIL import Image

from . import gaps, screen
from .phone import Phone


@cache
def _engine() -> Any:
    from rapidocr import RapidOCR  # extra opcional "ocr"

    return RapidOCR()


def available() -> bool:
    try:
        _engine()
    except ImportError:
        return False
    return True


def _read_labels(png: bytes) -> list[tuple[str, float, float]]:
    result = _engine()(png)
    boxes = [] if result.boxes is None else result.boxes
    return [(text, float(box[:, 0].mean()), float(box[:, 1].mean()))
            for box, text in zip(boxes, result.txts or ())]


async def _go_to_page(phone: Phone, size: screen.Size, number: int) -> None:
    # Dos pulsaciones: la primera sale de la app o del modo edicion, la segunda va a la pagina 1.
    for _ in range(2):
        await phone.press_button("home")
    width, height = size
    for _ in range(number - 1):
        await phone.swipe(screen.to_hid((int(width * .85), height // 2), size),
                          screen.to_hid((int(width * .12), height // 2), size), 0.3)
        await asyncio.sleep(0.8)


async def read_cells(phone: Phone, state: gaps.State) -> tuple[gaps.Cells, list[int]]:
    """Casillas por pagina, y las paginas que no se pudieron leer (widgets o nombres dudosos)."""
    cells: gaps.Cells = {}
    skipped: list[int] = []
    size = Image.open(io.BytesIO(await phone.screenshot())).size
    for n in range(1, len(state)):
        # Un widget ocupa varias casillas y no tiene nombre: esa pagina no se puede situar.
        if not all(i.get("displayName") for i in state[n]):
            skipped.append(n)
            continue
        await _go_to_page(phone, size, n)
        labels = await asyncio.to_thread(_read_labels, await phone.screenshot())
        if (found := gaps.locate(state[n], labels, *size)) is None:
            skipped.append(n)
        else:
            cells[n] = found
    return cells, skipped


async def restore(phone: Phone, moves: list[gaps.Move]) -> None:
    if not moves:
        return
    size = Image.open(io.BytesIO(await phone.screenshot())).size
    page = 0
    for number, _, source, target in moves:
        if number != page:
            await _go_to_page(phone, size, number)
            # Pulsacion larga en la casilla de destino, que esta libre: entra en modo edicion.
            empty = screen.to_hid(gaps.icon_center(target, *size), size)
            await phone.swipe(empty, empty, 0.05, hold=2.5)
            await asyncio.sleep(1)
            page = number
        await phone.swipe(screen.to_hid(gaps.icon_center(source, *size), size),
                          screen.to_hid(gaps.icon_center(target, *size), size), 1.5, hold=1, hold_end=0.5)
        await asyncio.sleep(1)
    await phone.press_button("home")
