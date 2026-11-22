"""Ejecuta subcomandos del propio agente (y pymobiledevice3) como subproceso, tambien congelado."""
import sys


def agent_argv(*args: str) -> list[str]:
    if getattr(sys, "frozen", False):
        return [sys.executable, *args]
    return [sys.executable, "-m", "ios_agent", *args]


def argv(*args: str) -> list[str]:
    return agent_argv("pmd3", *args)


def passthrough(args: list[str]) -> None:
    from pymobiledevice3.__main__ import main

    sys.argv = ["pymobiledevice3", *args]
    raise SystemExit(main())
