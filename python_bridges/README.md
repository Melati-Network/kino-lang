# KINO Python Bridges (`python_bridges/`)

Python orchestration, autonomous AI agent, MCP server, and rendering bridge packages connected to the core Rust compiler (`kino`) via deterministic contracts (`DiagnosticReport` JSON and `render_plan.json`).

All packages use **zero mandatory runtime dependencies** (Python 3.10+ standard library).

## Modules

1. **`ingest_engine/`** — Universal source extractors: amateur footage + SRT (dead-air trimming & tension scoring), stage/wayang marathon slicing (cues + HITL JSON overrides), editorial news articles + anchor images (`Editorial_FactLock`), literary/folklore markdown with copyright provenance, and identity-stripped `pattern_only` pacing arcs.
2. **`director_agent/`** — Multi-shot `.kino` dramaturgy synthesizer (`synthesizer.py`), autonomous multi-round self-healing loop (`healer.py`), and `kino-director` CLI (`python3 -m python_bridges.director_agent`).
3. **`previz_engine/`** — Python wrapper invoking `kino previz` plus an optional FFmpeg animatic command builder.
4. **`neural_renderer/`** — SHA-256 `ContentAddressedStore`, `OpenUsdHybridBackend` (emitting ASCII `.usda` camera scenes and hybrid shader/audio specs), `ScaleToZeroScheduler` worker lifecycle, and `kino-worker` CLI (`python3 -m python_bridges.neural_renderer`).
5. **`growth_agent/`** — Cultural glossary preservation, safe-zone `.ass`/`.srt` caption exporters, `-14LUFS`/`-1.0dBTP` compliance validation, strict lockstep `release_queue.json` publisher, and retention telemetry feedback loop.
6. **`mcp_server/`** — Universal Model Context Protocol (MCP) server exposing 11 tools, resources, and prompts over `stdio`, Streamable HTTP (`/mcp`), and OpenAPI 3.1.0 (`/openapi.json`) for Antigravity, Gemini, Claude, ChatGPT, and Cursor.
