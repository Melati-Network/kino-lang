"""MCP Transports: strict stdio JSON-RPC loop + Streamable HTTP server + OpenAPI 3.1 schema for ChatGPT Actions."""

from __future__ import annotations

from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import sys
from typing import Any
import uuid

from .protocol import KinoMcpServer, SERVER_NAME, SERVER_VERSION


def run_stdio(server: KinoMcpServer) -> None:
    """Run MCP over stdin/stdout (newline-delimited UTF-8 JSON-RPC). Logs go strictly to stderr."""
    stdin = sys.stdin.buffer
    stdout = sys.stdout.buffer

    for raw_line in stdin:
        line = raw_line.strip()
        if not line:
            continue
        try:
            payload = json.loads(line.decode("utf-8"))
        except (UnicodeDecodeError, json.JSONDecodeError) as exc:
            err = {
                "jsonrpc": "2.0",
                "id": None,
                "error": {"code": -32700, "message": f"Parse error: {exc}"},
            }
            stdout.write((json.dumps(err) + "\n").encode("utf-8"))
            stdout.flush()
            continue

        response = server.handle_message(payload)
        if response is not None:
            stdout.write((json.dumps(response, ensure_ascii=False) + "\n").encode("utf-8"))
            stdout.flush()


def build_openapi_spec(server: KinoMcpServer, server_url: str = "http://127.0.0.1:8765") -> dict[str, Any]:
    """Generate an OpenAPI 3.1.0 schema exposing all KINO tools for ChatGPT Custom GPT Actions & REST clients."""
    paths: dict[str, Any] = {}
    for tool in server.toolchain.list_tools():
        name = tool["name"]
        paths[f"/api/tools/{name}"] = {
            "post": {
                "operationId": name,
                "summary": tool["description"][:120],
                "description": tool["description"],
                "requestBody": {
                    "required": True,
                    "content": {
                        "application/json": {
                            "schema": tool["inputSchema"],
                        }
                    },
                },
                "responses": {
                    "200": {
                        "description": "Tool execution result",
                        "content": {
                            "application/json": {
                                "schema": {"type": "object"},
                            }
                        },
                    },
                    "400": {"description": "Invalid arguments"},
                    "401": {"description": "Unauthorized"},
                },
            }
        }

    return {
        "openapi": "3.1.0",
        "info": {
            "title": "KINO Cinematic Language API & MCP Server",
            "version": SERVER_VERSION,
            "description": (
                "Deterministic cinematic programming language, autonomous compiler, 3D previz, "
                "and scale-to-zero render DAG orchestration API for AI agents."
            ),
        },
        "servers": [{"url": server_url}],
        "paths": paths,
    }


def create_http_server(
    server: KinoMcpServer,
    host: str = "127.0.0.1",
    port: int = 8765,
    api_key: str | None = None,
) -> ThreadingHTTPServer:
    """Create a Streamable HTTP MCP + REST/OpenAPI server."""

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, format: str, *args: Any) -> None:
            sys.stderr.write(f"[kino-mcp http] {format % args}\n")

        def _send_cors(self) -> None:
            self.send_header("Access-Control-Allow-Origin", "*")
            self.send_header("Access-Control-Allow-Methods", "GET, POST, DELETE, OPTIONS")
            self.send_header("Access-Control-Allow-Headers", "Content-Type, Authorization, Mcp-Session-Id")
            self.send_header("Access-Control-Expose-Headers", "Mcp-Session-Id")

        def _send_json(self, status: int, body: Any, extra_headers: dict[str, str] | None = None) -> None:
            data = json.dumps(body, ensure_ascii=False).encode("utf-8")
            self.send_response(status)
            self.send_header("Content-Type", "application/json; charset=utf-8")
            self.send_header("Content-Length", str(len(data)))
            self._send_cors()
            if extra_headers:
                for k, v in extra_headers.items():
                    self.send_header(k, v)
            self.end_headers()
            self.wfile.write(data)

        def _check_auth(self) -> bool:
            if not api_key:
                return True
            auth = self.headers.get("Authorization", "")
            if auth == f"Bearer {api_key}":
                return True
            self._send_json(HTTPStatus.UNAUTHORIZED, {"error": "Unauthorized: valid Bearer token required"})
            return False

        def _read_json_body(self) -> Any:
            length = int(self.headers.get("Content-Length") or "0")
            raw = self.rfile.read(length) if length > 0 else b"{}"
            return json.loads(raw.decode("utf-8"))

        def do_OPTIONS(self) -> None:  # noqa: N802
            self.send_response(HTTPStatus.NO_CONTENT)
            self._send_cors()
            self.end_headers()

        def do_GET(self) -> None:  # noqa: N802
            path = self.path.split("?", 1)[0]
            if path == "/health":
                self._send_json(
                    HTTPStatus.OK,
                    {
                        "status": "ok",
                        "server": SERVER_NAME,
                        "version": SERVER_VERSION,
                        "kino_bin": server.toolchain.kino_bin,
                        "tools": len(server.toolchain.list_tools()),
                    },
                )
                return
            if path == "/openapi.json":
                host_hdr = self.headers.get("Host") or f"{host}:{self.server.server_port}"
                scheme = self.headers.get("X-Forwarded-Proto") or "http"
                self._send_json(HTTPStatus.OK, build_openapi_spec(server, server_url=f"{scheme}://{host_hdr}"))
                return
            if path == "/mcp":
                self.send_response(HTTPStatus.METHOD_NOT_ALLOWED)
                self._send_cors()
                self.send_header("Allow", "POST, DELETE, OPTIONS")
                self.end_headers()
                return
            self._send_json(HTTPStatus.NOT_FOUND, {"error": f"Unknown path: {path}"})

        def do_DELETE(self) -> None:  # noqa: N802
            path = self.path.split("?", 1)[0]
            if path == "/mcp":
                if not self._check_auth():
                    return
                self.send_response(HTTPStatus.NO_CONTENT)
                self._send_cors()
                self.end_headers()
                return
            self._send_json(HTTPStatus.NOT_FOUND, {"error": f"Unknown path: {path}"})

        def do_POST(self) -> None:  # noqa: N802
            path = self.path.split("?", 1)[0]
            if path == "/mcp":
                if not self._check_auth():
                    return
                try:
                    payload = self._read_json_body()
                except (UnicodeDecodeError, json.JSONDecodeError) as exc:
                    self._send_json(
                        HTTPStatus.BAD_REQUEST,
                        {"jsonrpc": "2.0", "id": None, "error": {"code": -32700, "message": f"Parse error: {exc}"}},
                    )
                    return

                session_id = self.headers.get("Mcp-Session-Id") or str(uuid.uuid4())
                response = server.handle_message(payload)
                if response is None:
                    self.send_response(HTTPStatus.ACCEPTED)
                    self.send_header("Mcp-Session-Id", session_id)
                    self._send_cors()
                    self.end_headers()
                    return
                self._send_json(HTTPStatus.OK, response, extra_headers={"Mcp-Session-Id": session_id})
                return

            if path.startswith("/api/tools/"):
                if not self._check_auth():
                    return
                tool_name = path.removeprefix("/api/tools/")
                try:
                    arguments = self._read_json_body()
                    if not isinstance(arguments, dict):
                        raise ValueError("Request body must be a JSON object.")
                except (UnicodeDecodeError, json.JSONDecodeError, ValueError) as exc:
                    self._send_json(HTTPStatus.BAD_REQUEST, {"error": str(exc)})
                    return

                try:
                    result = server.toolchain.call_tool(tool_name, arguments)
                    self._send_json(HTTPStatus.OK, result)
                except KeyError:
                    self._send_json(HTTPStatus.NOT_FOUND, {"error": f"Unknown tool: {tool_name}"})
                except (ValueError, FileNotFoundError, RuntimeError) as exc:
                    self._send_json(HTTPStatus.BAD_REQUEST, {"error": str(exc)})
                return

            self._send_json(HTTPStatus.NOT_FOUND, {"error": f"Unknown path: {path}"})

    return ThreadingHTTPServer((host, port), Handler)


def run_http(
    server: KinoMcpServer,
    host: str = "127.0.0.1",
    port: int = 8765,
    api_key: str | None = None,
) -> None:
    httpd = create_http_server(server, host=host, port=port, api_key=api_key)
    sys.stderr.write(
        f"[kino-mcp] Listening on http://{host}:{port} "
        f"(MCP: /mcp | OpenAPI: /openapi.json | Health: /health | Auth: {'enabled' if api_key else 'disabled'})\n"
    )
    sys.stderr.flush()
    try:
        httpd.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        httpd.server_close()
