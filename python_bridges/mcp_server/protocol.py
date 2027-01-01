"""Zero-dependency JSON-RPC 2.0 Model Context Protocol (MCP) Server."""

from __future__ import annotations

import json
from typing import Any

from .tools import KinoToolchain


SUPPORTED_PROTOCOL_VERSIONS = ("2025-03-26", "2024-11-05")
SERVER_NAME = "kino-mcp"
SERVER_VERSION = "0.3.0"

SERVER_INSTRUCTIONS = (
    "You have access to the KINO deterministic cinematic programming language and compiler. "
    "Use `kino_language_guide` for syntax and mandatory physical units (`mm`, `s`, `fps`, `K`, `LUFS`, `f/`). "
    "Use `kino_direct` to turn stories, folklore, news articles, amateur SRT transcripts, stage transcripts, "
    "or viral pacing patterns directly into validated `.kino` scripts, `render_plan.json`, and 3D previz. "
    "Use `kino_check` and `kino_heal` to validate and auto-repair `.kino` code, `kino_plan` and `kino_diff` "
    "for deterministic SHA-256 RenderPlans and cache-hit analysis, `kino_previz` for interactive framing previews, "
    "`kino_build` for incremental OpenUSD/scale-to-zero execution, and `kino_verify_publish` before publishing."
)


def _rpc_error(req_id: Any, code: int, message: str, data: Any = None) -> dict[str, Any]:
    err: dict[str, Any] = {"code": code, "message": message}
    if data is not None:
        err["data"] = data
    return {"jsonrpc": "2.0", "id": req_id, "error": err}


def _rpc_result(req_id: Any, result: Any) -> dict[str, Any]:
    return {"jsonrpc": "2.0", "id": req_id, "result": result}


class KinoMcpServer:
    """Protocol handler decoupled from transport (works identically over stdio and Streamable HTTP)."""

    def __init__(self, toolchain: KinoToolchain | None = None) -> None:
        self.toolchain = toolchain or KinoToolchain()

    def handle_message(self, payload: Any) -> dict[str, Any] | list[dict[str, Any]] | None:
        if isinstance(payload, list):
            if not payload:
                return _rpc_error(None, -32600, "Invalid Request: empty batch")
            responses = []
            for item in payload:
                res = self._handle_single(item)
                if res is not None:
                    responses.append(res)
            return responses if responses else None
        return self._handle_single(payload)

    def _handle_single(self, msg: Any) -> dict[str, Any] | None:
        if not isinstance(msg, dict) or msg.get("jsonrpc") != "2.0" or "method" not in msg:
            return _rpc_error(
                msg.get("id") if isinstance(msg, dict) else None,
                -32600,
                "Invalid JSON-RPC 2.0 request",
            )

        method = msg["method"]
        params = msg.get("params") or {}
        is_notification = "id" not in msg
        req_id = msg.get("id")

        if method in ("notifications/initialized", "notifications/cancelled"):
            return None

        if is_notification:
            return None

        try:
            if method == "initialize":
                requested = params.get("protocolVersion")
                negotiated = requested if requested in SUPPORTED_PROTOCOL_VERSIONS else SUPPORTED_PROTOCOL_VERSIONS[0]
                return _rpc_result(
                    req_id,
                    {
                        "protocolVersion": negotiated,
                        "capabilities": {
                            "tools": {"listChanged": False},
                            "resources": {"listChanged": False},
                            "prompts": {"listChanged": False},
                        },
                        "serverInfo": {
                            "name": SERVER_NAME,
                            "version": SERVER_VERSION,
                        },
                        "instructions": SERVER_INSTRUCTIONS,
                    },
                )

            if method == "ping":
                return _rpc_result(req_id, {})

            if method == "tools/list":
                return _rpc_result(req_id, {"tools": self.toolchain.list_tools()})

            if method == "tools/call":
                tool_name = params.get("name")
                arguments = params.get("arguments") or {}
                if not isinstance(tool_name, str) or not isinstance(arguments, dict):
                    return _rpc_error(req_id, -32602, "Invalid params for tools/call")
                try:
                    data = self.toolchain.call_tool(tool_name, arguments)
                    return _rpc_result(
                        req_id,
                        {
                            "content": [{"type": "text", "text": json.dumps(data, indent=2, ensure_ascii=False)}],
                            "structuredContent": data,
                            "isError": False,
                        },
                    )
                except KeyError:
                    return _rpc_error(req_id, -32602, f"Unknown tool: {tool_name}")
                except (ValueError, FileNotFoundError, RuntimeError) as exc:
                    err_payload = {"status": "ERROR", "message": str(exc)}
                    return _rpc_result(
                        req_id,
                        {
                            "content": [{"type": "text", "text": json.dumps(err_payload, indent=2)}],
                            "structuredContent": err_payload,
                            "isError": True,
                        },
                    )

            if method == "resources/list":
                return _rpc_result(req_id, {"resources": self.toolchain.list_resources()})

            if method == "resources/read":
                uri = params.get("uri")
                if not isinstance(uri, str):
                    return _rpc_error(req_id, -32602, "Invalid params: `uri` must be a string")
                try:
                    item = self.toolchain.read_resource(uri)
                    return _rpc_result(req_id, {"contents": [item]})
                except (FileNotFoundError, ValueError) as exc:
                    return _rpc_error(req_id, -32602, str(exc))

            if method == "prompts/list":
                return _rpc_result(req_id, {"prompts": self.toolchain.list_prompts()})

            if method == "prompts/get":
                pname = params.get("name")
                pargs = params.get("arguments") or {}
                if not isinstance(pname, str):
                    return _rpc_error(req_id, -32602, "Invalid params: `name` must be a string")
                try:
                    prompt = self.toolchain.get_prompt(pname, pargs)
                    return _rpc_result(req_id, prompt)
                except KeyError:
                    return _rpc_error(req_id, -32602, f"Unknown prompt: {pname}")

            return _rpc_error(req_id, -32601, f"Method not found: {method}")
        except Exception as exc:  # pragma: no cover - defensive protocol guard
            return _rpc_error(req_id, -32603, f"Internal error: {exc}")
