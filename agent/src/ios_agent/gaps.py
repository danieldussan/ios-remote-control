"""Huecos de la pantalla de inicio: SpringBoard no los guarda al escribir, asi que se anotan y se rehacen.

Una casilla es su numero en orden de lectura: fila * 4 + columna.
"""
from __future__ import annotations

import re
from typing import Any

State = list[list[dict[str, Any]]]
Cells = dict[int, dict[str, int]]  # pagina -> identidad del icono -> casilla
Move = tuple[int, str, int, int]  # pagina, nombre, casilla actual, casilla deseada

COLUMNS, ROWS = 4, 6
# ponytail: proporciones medidas en un iPhone de 6 filas en vertical; en otra rejilla no casan
# los nombres y la pagina se omite (no se mueve nada). Calibrar aqui.
FIRST_X, STEP_X = 0.153, 0.2305
FIRST_LABEL_Y, STEP_Y = 0.1695, 0.1161
ICON_ABOVE_LABEL = 0.054


def key(icon: dict[str, Any]) -> str:
    return icon.get("bundleIdentifier") or icon.get("displayName") or ""


def normalize(text: str) -> str:
    # El OCR pierde espacios y no ve las marcas invisibles de algunos nombres.
    return re.sub(r"[\W_]", "", text).casefold()


def cell_of_label(x: float, y: float, width: int, height: int) -> int | None:
    column = (x / width - FIRST_X) / STEP_X
    row = (y / height - FIRST_LABEL_Y) / STEP_Y
    if abs(column - round(column)) > 0.3 or abs(row - round(row)) > 0.2:
        return None
    if not (0 <= round(column) < COLUMNS and 0 <= round(row) < ROWS):
        return None
    return round(row) * COLUMNS + round(column)


def icon_center(cell: int, width: int, height: int) -> tuple[int, int]:
    row, column = divmod(cell, COLUMNS)
    return (round((FIRST_X + STEP_X * column) * width),
            round((FIRST_LABEL_Y + STEP_Y * row - ICON_ABOVE_LABEL) * height))


def locate(page: list[dict[str, Any]], labels: list[tuple[str, float, float]],
           width: int, height: int) -> dict[str, int] | None:
    """Casilla de cada icono segun los nombres leidos, o None si queda alguna en duda."""
    names = [normalize(i.get("displayName") or "") for i in page]
    if not all(names) or len(set(names)) != len(names):
        return None
    read: dict[int, int] = {}  # posicion en la lista -> casilla
    for i, name in enumerate(names):
        found = [c for text, x, y in labels
                 if normalize(text) == name and (c := cell_of_label(x, y, width, height)) is not None]
        if len(found) == 1:
            read[i] = found[0]
    # El OCR a veces pierde un numero ("Proxy 4" -> "Proxy"). La lista va en orden de lectura: entre
    # dos vecinos leidos sin casillas de sobra solo hay un sitio posible.
    cells: dict[str, int] = {}
    for i, icon in enumerate(page):
        if i not in read:
            left = max((j for j in read if j < i), default=-1)
            right = min((j for j in read if j > i), default=None)
            if right is None or read[right] - read.get(left, -1) != right - left:
                return None
        cells[key(icon)] = read[i] if i in read else read.get(left, -1) + i - left
    return cells


def plan(before: State, after: State, cells: Cells) -> tuple[State, list[Move], list[str]]:
    """Ordena `after` dejando al final los iconos sueltos y dice a donde arrastrar cada uno."""
    after = [list(page) for page in after]
    moves: list[Move] = []
    lost: list[str] = []
    for n, where in cells.items():
        # Suelto = tenia algun hueco delante: su casilla iba por detras de su posicion en la lista.
        floating = {key(icon): where[key(icon)] for i, icon in enumerate(before[n]) if where[key(icon)] > i}
        page = sorted(after[n], key=lambda icon: floating.get(key(icon), -1))
        after[n] = page
        # De atras hacia delante, para no soltar un icono encima de otro aun sin mover.
        for source in range(len(page) - 1, -1, -1):
            target = floating.get(key(page[source]))
            if target is None or target == source:
                continue
            name = page[source].get("displayName") or ""
            if target < len(page):
                lost.append(name)  # las apps o carpetas nuevas ya ocupan su sitio
            else:
                moves.append((n, name, source, target))
    return after, moves, lost
