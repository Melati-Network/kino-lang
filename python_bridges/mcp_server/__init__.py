"""Universal Model Context Protocol (MCP) server exposing KINO to Gemini, Antigravity, Claude, ChatGPT, and Cursor."""

from .protocol import KinoMcpServer, SERVER_NAME, SERVER_VERSION, SUPPORTED_PROTOCOL_VERSIONS
from .tools import KINO_CHEAT_SHEET, KinoToolchain, PROMPT_DEFINITIONS, TOOL_DEFINITIONS
from .transports import build_openapi_spec, create_http_server, run_http, run_stdio

__all__ = [
    "KinoMcpServer",
    "KinoToolchain",
    "SERVER_NAME",
    "SERVER_VERSION",
    "SUPPORTED_PROTOCOL_VERSIONS",
    "KINO_CHEAT_SHEET",
    "TOOL_DEFINITIONS",
    "PROMPT_DEFINITIONS",
    "build_openapi_spec",
    "create_http_server",
    "run_stdio",
    "run_http",
]
