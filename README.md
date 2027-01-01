# KINO (`kino-lang`)

> **Deterministic Cinematic Programming Language, Autonomous Rust Compiler, 3D Previz Engine & Universal MCP Server for AI Agents**

[![CI](https://github.com/Melati-Network/kino-lang/actions/workflows/ci.yml/badge.svg)](https://github.com/Melati-Network/kino-lang/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

**KINO** transforms any raw source — amateur footage transcripts, multi-hour stage performances, news articles with anchor images, folklore/novel chapters, or viral pacing arcs — into a **statically typed, continuity-locked cinematic script (`.kino`)** compiled in Rust before a single GPU frame is rendered.

With its built-in, **zero-dependency MCP server**, any AI client (**Gemini CLI, Antigravity (AGY), Claude Desktop, Claude Code, ChatGPT, Cursor**) can author, validate, auto-heal, format, diff, preview, and build KINO projects automatically.

> **Important Role Distinction:** KINO is the *deterministic director, script supervisor, continuity checker, and DAG scheduler* — not a pixel-generating diffusion model itself. Final photorealistic live-action moving video is rendered by pluggable backends behind `python_bridges/neural_renderer/` (OpenUSD/Blender, 3DGS, or external video AI APIs) driven by KINO's verified `render_plan.json`.

---

## Documentation & Guides

- **[Complete Beginner-to-Pro Tutorial](docs/TUTORIAL.md)** — step-by-step walkthrough from installation to multi-episode continuity and lockstep publishing.
- **[Universal MCP Setup Guide](docs/MCP_SETUP.md)** — copy-paste configuration for **Antigravity (AGY), Gemini CLI, Claude Desktop, Claude Code, ChatGPT (Remote MCP & Custom GPT Actions), and Cursor**.
- **[Language Specification (v2.0-unified)](SPEC.md)** — architecture, physical unit system, diagnostic JSON contract, and DAG IR.
- **[AI Agent Skill (`skills/kino/SKILL.md`)](skills/kino/SKILL.md)** — ready-to-install instructions for autonomous AI coding/directing agents.

---

## Quick Start (2 Minutes)

```bash
# 1. Clone and build the Rust compiler
git clone https://github.com/Melati-Network/kino-lang.git
cd kino-lang
cargo build --release

# 2. (Optional) Install CLI & MCP entrypoints (zero external pip dependencies!)
pip install -e .

# 3. Run all Rust + Python test suites
cargo test --workspace
pytest python_bridges/tests -v
```

### Connect Any AI via MCP
Print the ready-to-paste config for your AI client with your exact local paths:

```bash
python3 -m python_bridges.mcp_server --print-config agy
python3 -m python_bridges.mcp_server --print-config gemini
python3 -m python_bridges.mcp_server --print-config claude-desktop
python3 -m python_bridges.mcp_server --print-config claude-code
python3 -m python_bridges.mcp_server --print-config chatgpt
python3 -m python_bridges.mcp_server --print-config cursor
```

### Try One-Shot Autonomous Directing
```bash
# Turn a folklore story into a self-healed .kino script, render_plan.json, and interactive 3D previz
python3 -m python_bridges.director_agent --kino-bin ./target/release/kino \
  folklore --text examples/inputs/folklore_rawa_pening.md \
  --name Rawa_Pening_Ep01 --out-dir out/rawa_pening
```

Open `out/rawa_pening/previz/previz_player.html` in your browser to scrub animated 3D camera rigs, switch between `2.39:1` Cinema Wide and `9:16` Mobile Short safe zones, and inspect SHA-256 DAG hashes!

### Core Compiler CLI Examples
```bash
# Validate a .kino script with structured JSON diagnostics (and strict cross-file canon validation)
./target/release/kino check examples/folklore_rawa_pening.kino --strict-canon --format json

# Format canonically while preserving comments and keeping plan_hash unchanged
./target/release/kino fmt --write examples/ep_002_bimas_vow.kino

# Compile into a deterministic Merkle-hashed RenderPlan
./target/release/kino plan examples/ep_002_bimas_vow.kino --out out/plan_v1.json

# Inspect cache hit ratio between two plan versions
./target/release/kino diff out/plan_v1.json out/plan_v2.json

# Generate local headless previz (manifest + storyboard.svg + interactive 3D player)
./target/release/kino previz out/plan_v1.json --out out/previz

# Execute incremental DAG build with pluggable backends: stub | ffmpeg | blender | fal | veo | runway
python3 -m python_bridges.neural_renderer build \
  --plan out/plan_v1.json --store .kino_cache --out-dir out/render --backend ffmpeg

# Auto-ingest a raw .mp4 directly (no .srt needed: FFmpeg scene cuts + silence trimming)
python3 -m python_bridges.director_agent --kino-bin ./target/release/kino \
  auto_media --video raw_phone_clip.mp4 --name Raw_Short --out-dir out/raw_short

# Verify strict lockstep & duplicate-publish protection before uploading
./target/release/kino verify-publish \
  --plan out/plan_v1.json \
  --manifest out/render/Clip_002_Bimas_Vow_mobile_short.manifest.json \
  --ledger out/release_ledger.json
```

---

## Features Overview

- **Core Rust Compiler & Tooling (`crates/`)**:
  - `kino-diagnostic` — Structured JSON diagnostics (`E_CONTINUITY_MISMATCH`, `E_INVALID_TIMELINE_RANGE`, `E_TIMELINE_OVERLAP`, `E_TIMELINE_GAP`, `E_INVALID_PHYSICAL_UNIT`, `E_FIDELITY_VIOLATION`, `E_MISSING_CANON_FILE`, `E_UNKNOWN_CANON_ENTITY`, `E_LOCKSTEP_HASH_MISMATCH`, `E_DUPLICATE_PUBLISH`).
  - `kino-lexer-parser` — Physical-unit lexer (`mm`, `cm`, `m`, `m/s`, `ms`, `s`, `fps`, `deg`, `K`, `EV`, `LUFS`, `dBTP`, `kHz`, `f/<n>`, timecodes, aspect ratios, resolutions), comment capture (`//`, `/* */`), and flat arena AST parser.
  - `kino-typecheck` — Mandatory physical unit checks, timeline solver, fidelity contracts, cross-file `canon` / `import` resolution & entity validation (`--strict-canon`), and cross-episode `StateSnapshot` continuity verification.
  - `kino-dag` — Deterministic SHA-256 content-addressed DAG IR (`render_plan.json`), Edit Ledger, and `diff_plans` cache-hit analyzer.
  - `kino-publish` — Strict lockstep hash verifier and duplicate-publish `ReleaseLedger`.
  - `kino-fmt` — Idempotent, comment-preserving canonical AST formatter that keeps `plan_hash` invariant.
  - `kino-previz` — Optics FOV math, `2.39:1` / `16:9` / `9:16` safe zones, SVG storyboard contact sheet, and interactive HTML5 3D wireframe previz player.
  - `kino-cli` — `kino` CLI (`check`, `plan`, `fmt`, `diff`, `previz`, `verify-publish`, `emit-state`).
  - `kino-lsp` — Zero-extra-dependency Rust Language Server (`publishDiagnostics`, `formatting`, `completion`, `hover`) paired with the VS Code extension in `editors/vscode-kino/`.
- **Python Bridges & Universal MCP Server (`python_bridges/`)**:
  - `mcp_server` — Zero-dependency MCP server (`stdio` + Streamable HTTP `/mcp` + OpenAPI 3.1.0 `/openapi.json`) exposing 11 tools, resources, and prompts.
  - `ingest_engine` — Extractors for raw `.mp4` auto-ingest (`ffprobe` + FFmpeg scene detection + `silencedetect` + optional local `whisper` CLI), amateur SRT, stage/wayang marathons (+ HITL overrides), editorial news (`Editorial_FactLock`), folklore/literature (with provenance), and identity-stripped `pattern_only` viral pacing.
  - `director_agent` — Multi-shot `.kino` synthesizer and autonomous multi-round `DiagnosticAutoHealer`.
  - `previz_engine` — Python wrapper around `kino previz` + optional FFmpeg animatic command builder.
  - `neural_renderer` — SHA-256 `ContentAddressedStore`, `ScaleToZeroScheduler`, `OpenUsdHybridBackend` (`.usda`), and pluggable render backends (`FfmpegCinemaBackend` + `FfmpegFinisher` H.264/AAC `-14LUFS` + `.ass` burn-in, `BlenderHeadlessBackend`, and `CloudVideoApiBackend` for `fal`, `veo`, and `runway`).
  - `growth_agent` — Cultural glossary, safe-zone `.ass`/`.srt` captions, `-14LUFS`/`-1.0dBTP` compliance check, lockstep `release_queue.json`, and retention telemetry feedback loop.
- **Editor Support & Multi-OS Releases**:
  - `editors/vscode-kino/` — VS Code TextMate syntax grammar, language configuration, and `kino-lsp` settings.
  - `.github/workflows/release.yml` — Automated prebuilt `kino` + `kino-lsp` binaries for Linux `x86_64`, macOS `arm64`/`x86_64`, and Windows `x86_64` with `SHA256SUMS.txt`.

---

## Repository Structure

```text
kino-lang/
├── SPEC.md
├── LICENSE
├── Cargo.toml
├── pyproject.toml
├── .github/workflows/
│   ├── ci.yml
│   └── release.yml
├── docs/
│   ├── TUTORIAL.md
│   └── MCP_SETUP.md
├── editors/
│   └── vscode-kino/
├── skills/
│   └── kino/SKILL.md
├── crates/
│   ├── kino-diagnostic/
│   ├── kino-lexer-parser/
│   ├── kino-typecheck/
│   ├── kino-dag/
│   ├── kino-publish/
│   ├── kino-fmt/
│   ├── kino-previz/
│   ├── kino-cli/
│   └── kino-lsp/
├── python_bridges/
│   ├── mcp_server/
│   ├── ingest_engine/
│   ├── director_agent/
│   ├── previz_engine/
│   ├── neural_renderer/
│   ├── growth_agent/
│   └── tests/
└── examples/
    ├── canon_mahabharata.kino
    ├── folklore_canon.kino
    ├── ep_001_opening.kino
    ├── ep_001_opening.kino_state
    ├── ep_002_bimas_vow.kino
    ├── amateur_dramatize.kino
    ├── editorial_news.kino
    ├── folklore_rawa_pening.kino
    └── inputs/
        ├── amateur_storm_transcript.srt
        ├── folklore_rawa_pening.md
        ├── port_logistics_article.md
        └── wayang_kurusetra_transcript.txt
```

## License

Released under the [MIT License](LICENSE).
