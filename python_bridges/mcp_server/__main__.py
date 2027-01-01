"""CLI entrypoint for KINO Universal MCP Server (`kino-mcp` or `python3 -m python_bridges.mcp_server`)."""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import sys

from .protocol import KinoMcpServer
from .tools import KinoToolchain
from .transports import run_http, run_stdio


def _format_client_config(client: str, workspace: Path, kino_bin: str, port: int) -> str:
    py = sys.executable
    stdio_entry = {
        "command": py,
        "args": ["-m", "python_bridges.mcp_server", "--transport", "stdio"],
        "env": {
            "PYTHONPATH": str(workspace),
            "KINO_BIN": kino_bin,
        },
    }
    if client in ("agy", "claude-desktop", "cursor"):
        return json.dumps({"mcpServers": {"kino": stdio_entry}}, indent=2)
    if client == "gemini":
        return json.dumps({"mcpServers": {"kino": {**stdio_entry, "trust": True}}}, indent=2)
    if client == "claude-code":
        return (
            f"claude mcp add kino "
            f"-e PYTHONPATH={workspace} "
            f"-e KINO_BIN={kino_bin} "
            f"-- {py} -m python_bridges.mcp_server --transport stdio"
        )
    if client == "chatgpt":
        return (
            "# 1. Start the KINO MCP HTTP server with a Bearer API key:\n"
            f"export KINO_MCP_API_KEY=\"change-me-secret-token\"\n"
            f"{py} -m python_bridges.mcp_server --transport http --host 127.0.0.1 --port {port}\n\n"
            f"# 2. Expose port {port} via HTTPS (Cloudflare Tunnel or ngrok):\n"
            f"cloudflared tunnel --url http://127.0.0.1:{port}\n\n"
            "# 3a. ChatGPT Remote MCP Connector URL:\n"
            "https://<your-tunnel-domain>/mcp   (Auth: Bearer <KINO_MCP_API_KEY>)\n\n"
            "# 3b. Or ChatGPT Custom GPT Actions OpenAPI Schema URL:\n"
            "https://<your-tunnel-domain>/openapi.json"
        )
    raise ValueError(f"Unsupported client: {client}")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        prog="kino-mcp",
        description="Universal Model Context Protocol (MCP) server for the KINO cinematic language.",
    )
    parser.add_argument("--transport", choices=["stdio", "http"], default="stdio")
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=8765)
    parser.add_argument("--kino-bin", default=None, help="Explicit path to compiled `kino` binary.")
    parser.add_argument("--workspace", default=None, help="Workspace root containing examples/ and SPEC.md.")
    parser.add_argument(
        "--api-key",
        default=os.environ.get("KINO_MCP_API_KEY"),
        help="Optional Bearer token required on HTTP `/mcp` and `/api/tools/*` endpoints.",
    )
    parser.add_argument(
        "--print-config",
        choices=["agy", "claude-desktop", "claude-code", "gemini", "chatgpt", "cursor"],
        help="Print ready-to-paste client configuration and exit.",
    )

    args = parser.parse_args(argv)
    toolchain = KinoToolchain(kino_bin=args.kino_bin, workspace_root=args.workspace)

    if args.print_config:
        print(_format_client_config(args.print_config, toolchain.workspace_root, toolchain.kino_bin, args.port))
        return 0

    server = KinoMcpServer(toolchain=toolchain)
    if args.transport == "stdio":
        run_stdio(server)
    else:
        run_http(server, host=args.host, port=args.port, api_key=args.api_key)
    return 0


if __name__ == "__main__":
    sys.exit(main())
