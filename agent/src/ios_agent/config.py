"""Configuracion persistente del agente (modo de conexion)."""
from __future__ import annotations

import json
import os
import secrets
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Optional

DEFAULT_RP_PORT = 49152


def config_path() -> Path:
    if env := os.environ.get("IOSRC_CONFIG"):
        return Path(env)
    base = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config")
    return base / "ios-remote-control" / "agent.json"


def access_key_path() -> Path:
    return config_path().with_name("access.key")


def ensure_access_key() -> str:
    """Clave de acceso al panel: se crea una vez y se reutiliza (la app de escritorio la lee del disco)."""
    p = access_key_path()
    try:
        key = p.read_text().strip()
        if len(key) >= 24:
            return key
    except OSError:
        pass
    key = secrets.token_urlsafe(32)
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(key)
    p.chmod(0o600)
    return key


@dataclass
class Config:
    mode: str = "usb"  # "usb" | "network" | "auto" (USB si hay cable, si no red)
    host: Optional[str] = None  # IP/nombre del iPhone en la tailnet (modo network)
    port: int = DEFAULT_RP_PORT
    udid: Optional[str] = None
    name: Optional[str] = None
    viewer_port: int = 8766  # puerto fijo del visor: lo publica tailscale serve

    def validate(self) -> None:
        if self.mode not in ("usb", "network", "auto"):
            raise ValueError("mode debe ser 'usb', 'network' o 'auto'")
        if self.mode != "usb" and not (self.host and self.udid):
            raise ValueError(f"modo {self.mode} requiere host y udid (empareja primero por USB)")
        if not 0 < int(self.port) < 65536:
            raise ValueError("puerto invalido")

    @classmethod
    def load(cls) -> "Config":
        try:
            data = json.loads(config_path().read_text())
        except (OSError, ValueError):
            return cls()
        return cls(**{k: v for k, v in data.items() if k in cls.__dataclass_fields__})

    def save(self) -> None:
        p = config_path()
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(json.dumps(asdict(self), indent=2))
        p.chmod(0o600)
