"""python -m ios_agent serve [--port N] | devmode [check|activate] | rp-serve ... | mcp | pmd3 <args>"""
import asyncio
import sys


def main() -> None:
    args = sys.argv[1:]
    cmd = args[0] if args else ""
    if cmd == "pmd3":
        from .pmd3 import passthrough
        passthrough(args[1:])
    elif cmd == "rp-serve":
        from .rpserve import main as rp_main
        rp_main(args[1:])
    elif cmd == "mcp":
        from .mcp_server import main as mcp_main
        mcp_main()
    elif cmd == "serve":
        import uvicorn
        from .api import create_app
        port = int(args[args.index("--port") + 1]) if "--port" in args else 8765
        uvicorn.run(create_app(port=port), host="127.0.0.1", port=port, log_level="info")
    elif cmd == "devmode":
        from .devmode import DevModeWizard
        from .pmd3_backend import Pmd3Backend

        async def go(sub: str) -> None:
            w = DevModeWizard(Pmd3Backend())
            async for ev in (w.activate() if sub == "activate" else w.check()):
                print(ev.state.value, ev.phase.value if ev.phase else "", ev.device or "", ev.detail, flush=True)

        asyncio.run(go(args[1] if len(args) > 1 else "check"))
    else:
        sys.exit("uso: python -m ios_agent serve [--port N] | devmode [check|activate] | rp-serve ... | mcp | pmd3 <args>")


if __name__ == "__main__":
    main()
