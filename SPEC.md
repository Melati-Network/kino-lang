# KINO: Deterministic Cinematic Programming Language, Autonomous Compiler & AI-Native Ecosystem

- **Specification Version:** `2.0-unified`
- **Date:** January 1, 2027
- **Target Platforms:** Linux / macOS / Windows (`x86_64` & `ARM64`) + GPU Compute (*Remote Worker* / *Cloud Scale-to-Zero*)
- **Paradigm:** Declarative-Hybrid, *Statically-Typed Physical Units*, *Immutable Scene IR*, *AI-Native Self-Healing*, *Universal Dramatic Compiler*, *MCP-First*

---

## 1. Executive Summary

**KINO** is a deterministic cinematic programming language and **Universal Dramatic Compiler** designed to transform any raw source into a validated, reproducible cinematic production plan — from amateur phone footage, news articles with anchor images, folklore/novel chapters, and viral pacing arcs, to multi-hour stage performances sliced into serialized 1–2 minute episodes.

**Rust** implements the fast, zero-GC core compiler (`crates/`), while **`.kino`** files serve as the single source of truth that humans and AI agents write, validate, format, and repair autonomously via structured JSON diagnostics and the built-in **Model Context Protocol (MCP)** server (`python_bridges/mcp_server/`). Heavy compute (*neural rendering*, *3DGS*, *diarization*, *batch GPU encoding*) is cleanly separated into `python_bridges/` using a cryptographically hashed `render_plan.json` contract.

> **Role Separation:** KINO is the *director, script supervisor, continuity checker, and DAG scheduler* — not a pixel-generating model itself. Photorealistic live-action video generation is executed by pluggable backends behind `python_bridges/neural_renderer/` (such as OpenUSD/Blender, 3DGS, or external video AI APIs) driven by KINO's verified `render_plan.json`.

---

## 2. Core Design Principles

1. **Single Canonical Syntax:** One compact syntax for cameras, lighting, blocking, dramaturgy, and timelines — minimizing LLM token usage and hallucinations.
2. **Mandatory Physical Unit Type System:** Unitless or mismatched physical values fail fast at compile time (`35mm`, `f/1.8`, `24fps`, `4800K`, `+1.5EV`, `-14LUFS`, `-1.0dBTP`, `1.8m`, `188cm`, `180deg`, `4.5m/s`, `48kHz`).
3. **Fidelity & Provenance Contracts (`fidelity` + *Edit Ledger*):** Distinguishes fact-locked journalism/documentaries (`Editorial_FactLock`, `Strict_Doc`) from creative dramatization (`Stylized_Cinema`, `Cinema_Reinvent`, `Folklore_Reimagine`), recording source URIs, copyright provenance, and timecodes for audit and rollback.
4. **Cross-Episode Continuity (`canon` + `StateSnapshot`):** Locks character identities, voiceprints, props, costume damage, and lighting moods across serialized episodes to prevent identity drift.
5. **Structured JSON Diagnostics for Self-Healing AI Loops:** Every compiler error emits deterministic JSON (`E_CONTINUITY_MISMATCH`, `E_INVALID_TIMELINE_RANGE`, `E_TIMELINE_OVERLAP`, `E_TIMELINE_GAP`, `E_INVALID_PHYSICAL_UNIT`, `E_FIDELITY_VIOLATION`, etc.) with exact `span` coordinates and an `auto_fix_hint`.
6. **Strict Lockstep Publishing (`kino-publish`):** Distribution rejects any rendered worker artifact whose `plan_hash` or `target_hash` does not match the compiled `RenderPlan`, and blocks duplicate uploads (`E_DUPLICATE_PUBLISH`).
7. **MCP-First Interoperability:** A zero-dependency MCP server exposes KINO over both `stdio` and Streamable HTTP (+ OpenAPI 3.1.0), enabling Gemini, Antigravity (AGY), Claude Desktop/Code, ChatGPT, and Cursor to author, validate, heal, preview, and execute KINO automatically.

---

## 3. Compiler Synchronization Pipeline (`crates/`)

```text
[.kino files + .kino_state]
          │
          ▼
  kino-lexer-parser  ──▶ Flat Arena Scene AST (accurate line/col Spans)
          │
          ▼
  kino-typecheck     ──▶ Physical unit validation (mm, ms, s, fps, K, EV, LUFS, f/...)
          │              + Timeline solver (ranges, overlaps, gaps, duration bounds)
          │              + Continuity & StateSnapshot verification across episodes
          │              + Fidelity lock enforcement
          ▼
  kino-dag           ──▶ Deterministic DAG IR + SHA-256 Content-Addressed Hashes
         / \             per shot / audio / shader / render target + Edit Ledger
        /   \
       ▼     ▼
[JSON Diag] [render_plan.json] ──▶ Self-healing AI loop / GPU Worker / kino-publish
```

---

## 4. Physical Data Types & Domain Validation

| Domain | Types | Literal Examples | Compiler Validation |
| :--- | :--- | :--- | :--- |
| **Time & Rhythm** | `Duration`, `Timecode`, `Rate` | `90s`, `450ms`, `02h14m10s`, `24fps` | Rejects `end <= start`, overlaps, unintended gaps, `fps <= 0` or `> 240` |
| **Optics** | `LengthMm` (`Focal`), `ApertureF`, `AngleDeg` | `35mm`, `85mm`, `f/1.8`, `180deg` | `lens > 0mm`, `0 < aperture <= 64`, valid angles |
| **Space & Motion** | `LengthM`, `LengthCm`, `SpeedMps` | `1.8m`, `188cm`, `4.5m/s` | Unit checking and realistic dimension bounds |
| **Light & Color** | `Kelvin`, `ExposureEv`, `ColorSpace` | `3200K`, `4800K`, `+1.5EV`, `ACEScg` | `1000K..=20000K`, `-12EV..=+12EV`, consistent color pipeline |
| **Audio** | `LoudnessLufs`, `TruePeakDbtp`, `FrequencyKhz` | `-14LUFS`, `-1.0dBTP`, `48kHz` | `-70..=0 LUFS`, `<= 0 dBTP`, `> 0 Hz/kHz` |
| **Targets** | `AspectRatio`, `Resolution` | `16:9`, `2.39:1`, `9:16`, `4096x1716` | Positive pixel dimensions and valid aspect ratios |

---

## 5. JSON Diagnostic Contract (`kino-diagnostic`)

```json
{
  "status": "COMPILE_ERROR",
  "error_code": "E_CONTINUITY_MISMATCH",
  "file": "examples/ep_002_bimas_vow.kino",
  "span": { "file": "examples/ep_002_bimas_vow.kino", "line": 24, "col": 5 },
  "entity": "Clip_002_Bimas_Vow.armor_state",
  "expected_from_prev_state": "Damaged_Cracked",
  "found_in_current": "Pristine",
  "auto_fix_hint": "Inherit armor_state = \"Damaged_Cracked\" from PrevState or add an explicit transition statement."
}
```

### Standard Diagnostic Codes (`kino-diagnostic`)

| Code | Meaning |
| :--- | :--- |
| `E_LEX_ERROR` / `E_PARSE_ERROR` | Syntax or unknown physical unit error |
| `E_INVALID_PHYSICAL_UNIT` | Missing or mismatched physical unit (`mm`, `fps`, `K`, `LUFS`, `f/`, etc.) |
| `E_OUT_OF_RANGE_VALUE` | Physically unrealistic literal value (e.g., `500K` or `+6LUFS`) |
| `E_INVALID_TIMELINE_RANGE` / `E_TIMELINE_OVERLAP` / `E_TIMELINE_GAP` / `E_TIMELINE_EXCEEDS_TARGET` | Timeline math & duration violations |
| `E_FIDELITY_VIOLATION` | `Editorial_FactLock` or `Strict_Doc` declared with `keep_facts: false` |
| `E_CONTINUITY_MISMATCH` | Episode state changed without an explicit `transition` statement |
| `E_MISSING_STATE_FILE` / `E_INVALID_STATE_FILE` | Missing or corrupt `.kino_state` snapshot |
| `E_MISSING_CANON_FILE` | Missing external `canon ... from "file.kino"` or unresolved `import <Universe>.*` (under `--strict-canon`) |
| `E_UNKNOWN_CANON_ENTITY` | `lock_entity` references an entity absent from the external canon file |
| `E_LOCKSTEP_HASH_MISMATCH` | Worker artifact `plan_hash` or `target_hash` does not match compiled `RenderPlan` |
| `E_DUPLICATE_PUBLISH` | Duplicate upload blocked by `ReleaseLedger` |

---

## 6. Deterministic `render_plan.json` (`kino-dag`) & Lockstep (`kino-publish`)

`render_plan.json` uses canonical sorted maps and SHA-256 hashing. A local edit to one shot (for example, changing lighting color temperature from `4800K` to `3200K`) invalidates only that shot's `shader_pass`, `composite`, `master_timeline`, and downstream target hashes — leaving `ingest`, `camera_pass`, and `audio_pass` reusable from cache. External `canon` files resolved during type-checking are merged into `canon_decls`, so editing a shared canon file automatically updates `canon_hash` and `plan_hash`.

`kino-publish` validates exact `plan_hash`, `episode_id`, `target_name`, and `target_hash` lockstep before admitting artifacts to `release_ledger.json`, and blocks duplicate uploads with `E_DUPLICATE_PUBLISH`.

---

## 7. Universal MCP Integration Layer (`python_bridges/mcp_server/`)

- **Zero runtime dependencies** (Python 3.10+ stdlib only).
- **Transports:** `stdio` (newline-delimited JSON-RPC 2.0) and Streamable HTTP (`/mcp`, `/health`, `/openapi.json`, `/api/tools/<name>` with optional Bearer token auth).
- **Capabilities:** 11 tools (`kino_language_guide`, `kino_check` (+ `strict_canon`), `kino_heal`, `kino_fmt`, `kino_plan`, `kino_diff`, `kino_previz`, `kino_direct` (+ raw `.mp4` auto-ingest), `kino_build` (+ `backend`: `stub|ffmpeg|blender|fal|veo|runway`), `kino_verify_publish`, `kino_analyze_retention`), read-only resources (`kino://cheat-sheet`, `kino://spec`, `kino://examples/*.kino`), and reusable prompt templates.

---

## 8. Implementation Roadmap Status

1. **Phase 1 (Complete):** Core Rust compiler (`kino-lexer-parser`, `kino-typecheck`, `kino-diagnostic`, `kino-dag`, `kino-publish`, `kino-cli`), multi-domain `.kino` examples, and initial Python bridge contracts.
2. **Phase 2 (Complete):** Idempotent canonical formatter (`kino-fmt`), DAG Cache Diff engine (`kino diff`), and headless local previz (`kino-previz`: `previz_manifest.json`, `storyboard.svg`, interactive 3D `previz_player.html`) with `9:16` / `16:9` / `2.39:1` safe zones.
3. **Phase 3 (Complete):** Universal Ingest (`ingest_engine`: amateur SRT, stage/wayang marathon + HITL overrides, editorial fact-lock, folklore/literary with provenance, and identity-stripped pattern-only pacing) + Autonomous Director Agent (`synthesizer.py` + `DiagnosticAutoHealer` self-healing loop).
4. **Phase 4 (Complete):** Scale-to-zero GPU worker scheduler + SHA-256 `ContentAddressedStore`, OpenUSD (`.usda`) hybrid backend, cultural glossary localization + safe-zone `.ass`/`.srt` captions, duplicate-publish guard, lockstep `release_queue.json`, and retention telemetry feedback loop.
5. **Phase 5 (Complete):** Universal zero-dependency MCP server (`stdio` + Streamable HTTP + OpenAPI 3.1.0), English documentation & tutorials, AI Agent Skill (`skills/kino/SKILL.md`), and public open-source release.
6. **v0.3 Upgrades (Complete):** Pluggable real render backends (`FfmpegCinemaBackend` + `FfmpegFinisher`, `BlenderHeadlessBackend`, `CloudVideoApiBackend` for `fal`/`veo`/`runway`), automatic raw `.mp4` ingest (`ffprobe` + scene cuts + `silencedetect` + optional `whisper`), comment-preserving `kino fmt`, cross-file `canon` resolver & entity validation (`--strict-canon`), zero-dep `kino-lsp` server, VS Code extension (`editors/vscode-kino/`), and multi-OS release workflow (`.github/workflows/release.yml`).
