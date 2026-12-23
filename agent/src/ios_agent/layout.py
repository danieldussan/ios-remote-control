"""Disposicion de la pantalla de inicio, en el formato de SpringBoard: paginas de iconos; el dock es la 0."""
from __future__ import annotations

from copy import deepcopy
from typing import Any

State = list[list[dict[str, Any]]]


def _is_folder(icon: dict[str, Any]) -> bool:
    return icon.get("listType") == "folder"


def summarize(state: State) -> list[dict[str, Any]]:
    def name(icon: dict[str, Any]) -> Any:
        if _is_folder(icon):
            return {"folder": icon.get("displayName"),
                    "apps": [name(i) for page in icon["iconLists"] for i in page]}
        return icon.get("displayName") or icon.get("iconType")

    return [{"page": n, "icons": [name(i) for i in page]} for n, page in enumerate(state)]


def move_to_folder(state: State, folder: str, apps: list[str], page: int) -> State:
    """Copia de la disposicion con esas apps dentro de la carpeta, que se crea en `page` si no existe."""
    state = deepcopy(state)
    if not 1 <= page < len(state):
        raise ValueError(f"pagina {page} no existe: hay de la 1 a la {len(state) - 1}")
    lists = state + [p for pg in state for i in pg if _is_folder(i) for p in i["iconLists"]]

    moved = []
    for app in apps:
        found = [(lst, i) for lst in lists for i in lst if not _is_folder(i) and i.get("displayName") == app]
        if len(found) != 1:
            raise ValueError(f"{app!r}: se esperaba una app con ese nombre y hay {len(found)}")
        lst, icon = found[0]
        lst.remove(icon)
        moved.append(icon)

    targets = [i for pg in state for i in pg if _is_folder(i) and i.get("displayName") == folder]
    if len(targets) > 1:
        raise ValueError(f"hay {len(targets)} carpetas llamadas {folder!r}")
    if targets:
        inside = [i for p in targets[0]["iconLists"] for i in p] + moved
    else:
        targets = [{"displayName": folder, "listType": "folder"}]
        state[page].append(targets[0])
        inside = moved
    targets[0]["iconLists"] = [inside[n:n + 9] for n in range(0, len(inside), 9)]

    # iOS no admite carpetas vacias.
    for pg in state:
        pg[:] = [i for i in pg if not _is_folder(i) or any(i["iconLists"])]
    return state
