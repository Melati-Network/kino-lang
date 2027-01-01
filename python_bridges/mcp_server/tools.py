"""Universal KINO MCP Toolchain — 11 tools, resources, and prompts for any AI client."""

from __future__ import annotations

import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
from typing import Any

from python_bridges.director_agent import (
    DirectorOptions,
    direct_and_compile,
    heal_kino_file,
)
from python_bridges.growth_agent import (
    RetentionTelemetry,
    analyze_retention_telemetry,
    verify_and_enqueue_release,
)
from python_bridges.ingest_engine import (
    ingest_amateur_video,
    ingest_editorial_article,
    ingest_literary_text,
    ingest_pattern_only,
    ingest_wayang_marathon,
)
from python_bridges.neural_renderer import (
    ContentAddressedStore,
    ScaleToZeroScheduler,
    create_render_backend,
    load_render_plan,
)
from python_bridges.previz_engine import generate_previz


KINO_CHEAT_SHEET = """# KINO v2.0-unified Quick Language Reference

KINO is a deterministic, statically-typed cinematic programming language compiled in Rust.
AI agents write `.kino` scripts, validate them via `kino_check`, repair errors automatically via `kino_heal` (or patch from JSON diagnostics), compile to a Merkle-hashed `render_plan.json` via `kino_plan`, preview framing via `kino_previz`, and execute incremental DAG renders via `kino_build`.

## Core Physical Units (Mandatory!)
- Time & Rhythm: `ms`, `s`, `fps`, timecodes `02h14m10s` (e.g. `90s`, `450ms`, `24fps`)
- Optics: `mm`, `f/<n>`, `deg` (e.g. `35mm`, `85mm`, `f/1.8`, `180deg`)
- Space & Motion: `m`, `cm`, `m/s` (e.g. `1.8m`, `188cm`, `4.5m/s`)
- Light & Color: `K` (1000–20000), `EV` (-12..+12), `ACEScg` (e.g. `3600K`, `+1.5EV`)
- Audio: `LUFS` (-70..0), `dBTP` (<= 0), `kHz`, `Hz` (e.g. `-14LUFS`, `-1.0dBTP`, `48kHz`)
- Ratios & Resolutions: `16:9`, `9:16`, `2.39:1`, `4096x1716`, `1080x1920`

## Top-Level Blocks
- `import <Universe>.*`
- `import state from "prev.kino_state" as PrevState`
- `canon <Name> { ... }`
- `localization <Name> { ... }`
- `master_targets <Name> { cinema_wide: Target(...), mobile_short: Target(...) }`
- `film "<Title>" (format: 16:9, fps: 24fps, color: ACEScg) { ... }`
- `episode <Name> (target_duration: 90s, fps: 24fps, color: ACEScg) requires continuity(PrevState) { ... }`

## Minimal Valid Film Example
```kino
film "Midnight_Storm" (format: 16:9, fps: 24fps, color: ACEScg) {
    source Raw = ingest_video("phone_capture.mp4") {
        mode: Amateur_Footage,
        extract: [transcript_with_emotion, motion_beats, audio_stems]
    }
    dramaturgy Plan = ai_script_from(Raw) {
        arc: ThreeAct_Short(target: 60s),
        fidelity: Stylized_Cinema,
        keep_facts: true,
        hook_at: 0.0s .. 3.0s
    }
    sequence Opening [0.0s .. 12.0s] from Plan {
        lighting: Relight(mood: "neon_rain", temp: 4800K),
        audio: [dialogue_clean(-14LUFS), ambient_rain]
        shot Wide [0.0s .. 5.0s]: camera(24mm, f/4.0, rig: Crane_Slow);
        shot Hero [5.0s .. 12.0s]: camera(50mm, f/1.8, rig: Dolly_In, height: 0.7m);
    }
}
```

## Fidelity Modes
- `Editorial_FactLock` / `Strict_Doc`: requires `keep_facts: true` (factual news/documentary lock).
- `Stylized_Cinema` / `Cinema_Reinvent` / `Folklore_Reimagine`: creative dramatization and restaging.

## Continuity Across Episodes
- Declare `import state from "ep_001.kino_state" as PrevState` and `requires continuity(PrevState)`.
- Declare `state { armor_state: "...", lighting_mood: "..." }` and `export state -> "ep_002.kino_state"`.
- If a state property changes from `PrevState`, you MUST add:
  `transition <field> from "<old>" to "<new>" reason "<why>"`

## Supported Camera Rig Moves
`Crane_Slow`, `Crane_Down`, `Dolly_In`, `Dolly_Out`, `Shoulder_Sway`, `SlowPushIn`, `Slider_Horizontal`, `Macro_Scan`, `Orbit`, `Handheld`

## Style Families
1. Hollywood Live-Action / Epic Cinema
2. Dark Myth / Gritty Fantasy
3. Stylized 3D / Pixar-Grade Animation
4. 3DGS / Neural Heritage Realism
5. Anime / Graphic Novel Motion
6. Documentary / Archival Hybrid

## Recommended AI Workflow
1. Call `kino_language_guide` once if writing `.kino` code from scratch.
2. For raw text/article/SRT/story input, call `kino_direct` in one shot.
3. For custom `.kino` code, call `kino_check` → `kino_heal` (if errors) → `kino_plan` → `kino_previz`.
4. To inspect cache savings after editing lighting/audio/camera, call `kino_diff`.
5. To execute incremental DAG passes & emit OpenUSD `.usda` + lockstep manifests, call `kino_build`.
6. Before publishing any rendered asset, call `kino_verify_publish`.
"""


def _safe_slug(name: str) -> str:
    cleaned = re.sub(r"[^A-Za-z0-9_]+", "_", name.strip()).strip("_")
    return cleaned or "kino_project"


def _repo_root() -> Path:
    return Path(__file__).resolve().parents[2]


def discover_kino_bin(explicit: str | None = None, workspace_root: Path | None = None) -> str:
    """Resolve the `kino` compiler binary path reliably across local & installed setups."""
    if explicit:
        return str(explicit)
    env_bin = os.environ.get("KINO_BIN")
    if env_bin:
        return env_bin
    roots = []
    if workspace_root is not None:
        roots.append(workspace_root)
    roots.append(_repo_root())
    exe_name = "kino.exe" if os.name == "nt" else "kino"
    for root in roots:
        for profile in ("release", "debug"):
            candidate = root / "target" / profile / exe_name
            if candidate.exists():
                return str(candidate)
    which_bin = shutil.which("kino")
    if which_bin:
        return which_bin
    return str(_repo_root() / "target" / "debug" / exe_name)


def _parse_json_stdout(stdout: str, stderr: str, returncode: int) -> dict[str, Any]:
    text = (stdout or "").strip()
    if text:
        try:
            return json.loads(text)
        except json.JSONDecodeError:
            pass
    return {
        "status": "OK" if returncode == 0 else "COMPILE_ERROR",
        "returncode": returncode,
        "stdout": text,
        "stderr": (stderr or "").strip(),
    }


def _find_imported_state_filename(source: str) -> str | None:
    m = re.search(r'import\s+state\s+from\s+"([^"]+)"\s+as\s+\w+', source)
    return m.group(1) if m else None


TOOL_DEFINITIONS: list[dict[str, Any]] = [
    {
        "name": "kino_language_guide",
        "description": "Return the KINO v2.0-unified syntax cheat sheet, mandatory physical units, fidelity modes, continuity rules, camera rigs, and minimal templates.",
        "inputSchema": {
            "type": "object",
            "properties": {},
            "additionalProperties": False,
        },
    },
    {
        "name": "kino_check",
        "description": "Validate a KINO (.kino) script for syntax, mandatory physical units (mm, ms, s, fps, K, EV, LUFS, f/), timeline overlap/gaps, fidelity locks, and cross-episode continuity. Accepts inline `source` or `file_path`.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "source": {"type": "string", "description": "Inline `.kino` source code."},
                "file_path": {"type": "string", "description": "Path to an existing `.kino` file."},
                "allow_shot_gaps": {"type": "boolean", "default": False},
                "prev_state_json": {
                    "type": "object",
                    "description": "Optional previous `.kino_state` JSON object used when checking inline source with `requires continuity(...)`.",
                },
            },
            "additionalProperties": False,
        },
    },
    {
        "name": "kino_heal",
        "description": "Autonomously repair errors in a `.kino` script (`E_CONTINUITY_MISMATCH`, `E_INVALID_TIMELINE_RANGE`, `E_TIMELINE_OVERLAP`, `E_TIMELINE_GAP`, `E_INVALID_PHYSICAL_UNIT`, `E_FIDELITY_VIOLATION`) using KINO's self-healing compiler loop.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "source": {"type": "string", "description": "Inline `.kino` source code to repair."},
                "file_path": {"type": "string", "description": "Path to an existing `.kino` file to repair in-place."},
                "continuity_policy": {
                    "type": "string",
                    "enum": ["transition", "inherit"],
                    "default": "transition",
                },
                "max_attempts": {"type": "integer", "minimum": 1, "maximum": 10, "default": 6},
                "prev_state_json": {
                    "type": "object",
                    "description": "Optional previous `.kino_state` JSON object for inline continuity healing.",
                },
            },
            "additionalProperties": False,
        },
    },
    {
        "name": "kino_fmt",
        "description": "Format a `.kino` script into KINO's canonical, token-efficient style without altering its semantic `plan_hash`.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "source": {"type": "string", "description": "Inline `.kino` source code."},
                "file_path": {"type": "string", "description": "Path to an existing `.kino` file."},
                "write": {"type": "boolean", "default": False, "description": "Overwrite `file_path` in-place when true."},
            },
            "additionalProperties": False,
        },
    },
    {
        "name": "kino_plan",
        "description": "Compile a `.kino` script into a deterministic, Merkle/SHA-256 content-addressed `render_plan.json` containing DAG passes, multi-ratio targets, Edit Ledger, and next continuity snapshot.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "source": {"type": "string", "description": "Inline `.kino` source code."},
                "file_path": {"type": "string", "description": "Path to an existing `.kino` file."},
                "out_path": {"type": "string", "description": "Optional output path for `render_plan.json`."},
                "emit_state": {"type": "boolean", "default": False},
                "prev_state_json": {"type": "object", "description": "Optional previous `.kino_state` JSON for inline source compilation."},
                "include_plan": {"type": "boolean", "default": True, "description": "Include full render_plan JSON object in response."},
            },
            "additionalProperties": False,
        },
    },
    {
        "name": "kino_diff",
        "description": "Compare two RenderPlans (by file path or inline `.kino` source) to see reused cached DAG nodes, invalidated passes, and cache hit ratio before running GPU render jobs.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "base_plan_path": {"type": "string"},
                "next_plan_path": {"type": "string"},
                "base_source": {"type": "string"},
                "next_source": {"type": "string"},
            },
            "additionalProperties": False,
        },
    },
    {
        "name": "kino_previz",
        "description": "Generate a headless local 3D previz bundle (`previz_manifest.json`, `storyboard.svg`, interactive `previz_player.html`) with FOV optics and `2.39:1` / `16:9` / `9:16` safe zones.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "source": {"type": "string", "description": "Inline `.kino` source code."},
                "input_path": {"type": "string", "description": "Path to a `.kino` file or compiled `render_plan.json`."},
                "out_dir": {"type": "string", "description": "Directory to write previz artifacts."},
            },
            "additionalProperties": False,
        },
    },
    {
        "name": "kino_direct",
        "description": "One-shot autonomous director! Transforms raw story/folklore, news article, amateur SRT transcript, wayang/stage transcript, or abstract viral pacing pattern into a validated `.kino` script, `render_plan.json`, and 3D previz bundle.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "mode": {
                    "type": "string",
                    "enum": ["folklore", "editorial", "amateur", "wayang", "pattern_only"],
                },
                "project_name": {"type": "string", "description": "Project or episode name (identifier-friendly)."},
                "content": {"type": "string", "description": "Inline markdown, SRT transcript, stage transcript, or JSON array of pattern beats."},
                "input_path": {"type": "string", "description": "Optional path to source text/markdown/SRT/transcript file."},
                "video_uri": {"type": "string", "description": "Path or URI to raw video file. For `amateur` mode with a real local `.mp4` and no `content`/`input_path`, KINO automatically runs FFmpeg scene-cut and silence dead-air trimming (no SRT required)."},
                "use_whisper": {"type": "boolean", "default": False, "description": "Optional local `whisper` CLI hook when auto-ingesting raw media in `amateur` mode."},
                "images": {"type": "array", "items": {"type": "string"}, "description": "Optional supporting image paths/names for `editorial` mode."},
                "provenance": {"type": "string", "default": "Public_Domain_Folklore"},
                "target_duration_s": {"type": "integer", "minimum": 10, "maximum": 600, "default": 60},
                "dual_release": {"type": "boolean", "default": True},
                "primary_aspect": {"type": "string", "default": "16:9"},
                "prev_state_path": {"type": "string"},
                "export_state_path": {"type": "string"},
                "armor_state": {"type": "string", "default": "Default"},
                "lighting_mood": {"type": "string", "default": "Night_Storm"},
                "out_dir": {"type": "string"},
            },
            "required": ["mode", "project_name"],
            "additionalProperties": False,
        },
    },
    {
        "name": "kino_build",
        "description": "Execute a compiled RenderPlan (or inline `.kino` source) through KINO's Scale-to-Zero Worker, SHA-256 Content-Addressed Store, OpenUSD (`.usda`), and pluggable render backends (`stub`, `ffmpeg` real MP4, `blender` script/render, `fal`, `veo`, `runway`).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "plan_path": {"type": "string", "description": "Path to compiled `render_plan.json`."},
                "source": {"type": "string", "description": "Inline `.kino` source to compile and build."},
                "store_dir": {"type": "string", "description": "Content-addressed cache directory."},
                "out_dir": {"type": "string", "description": "Output directory for target artifacts and lockstep manifests."},
                "gpu_sku": {"type": "string", "enum": ["RTX_4090", "A6000", "L40S"], "default": "RTX_4090"},
                "backend": {
                    "type": "string",
                    "enum": ["stub", "ffmpeg", "blender", "fal", "veo", "runway"],
                    "default": "stub",
                    "description": "Render backend: `stub` (fast DAG/USD), `ffmpeg` (playable H.264/AAC -14LUFS MP4), `blender` (OpenUSD->Blender script/render), or cloud video APIs (`fal`, `veo`, `runway`).",
                },
                "captions_ass": {"type": "string", "description": "Optional `.ass` caption file to burn into FFmpeg/cloud masters."},
                "keyframes": {"type": "array", "items": {"type": "string"}, "description": "Optional keyframe image paths per shot for `ffmpeg` backend."},
                "dry_run": {"type": "boolean", "default": False, "description": "Generate scripts/payloads without invoking Blender or cloud video APIs."},
            },
            "additionalProperties": False,
        },
    },
    {
        "name": "kino_verify_publish",
        "description": "Verify cryptographic lockstep (`plan_hash` & `target_hash`) between a compiled `render_plan.json` and a worker artifact manifest, rejecting stale or duplicate uploads. Optionally enqueues into `release_queue.json`.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "plan_path": {"type": "string"},
                "manifest_path": {"type": "string"},
                "ledger_path": {"type": "string"},
                "queue_path": {"type": "string"},
                "title_en": {"type": "string"},
                "platform": {"type": "string", "default": "youtube_official_api"},
                "tags": {"type": "array", "items": {"type": "string"}},
            },
            "required": ["plan_path", "manifest_path"],
            "additionalProperties": False,
        },
    },
    {
        "name": "kino_analyze_retention",
        "description": "Analyze audience retention metrics (3s hook hold rate, average view percentage, sharpest drop-off) and return actionable pacing/camera recommendations for the next KINO episode.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "episode_id": {"type": "string"},
                "platform": {"type": "string", "default": "youtube_shorts"},
                "views": {"type": "integer", "minimum": 0},
                "hook_3s_hold_rate": {"type": "number", "minimum": 0.0, "maximum": 1.0},
                "avg_view_percentage": {"type": "number", "minimum": 0.0, "maximum": 1.0},
                "sharpest_dropoff_ms": {"type": "integer", "minimum": 0},
            },
            "required": ["episode_id", "views", "hook_3s_hold_rate", "avg_view_percentage"],
            "additionalProperties": False,
        },
    },
]


PROMPT_DEFINITIONS: list[dict[str, Any]] = [
    {
        "name": "direct_from_story",
        "description": "Turn a story, folklore excerpt, or novel chapter into a verified KINO film with 3D previz.",
        "arguments": [
            {"name": "project_name", "description": "Short project identifier", "required": True},
            {"name": "story_text", "description": "Story or folklore markdown text", "required": True},
        ],
    },
    {
        "name": "dramatize_amateur_video",
        "description": "Transform an amateur clip transcript (SRT) into a dramatic multi-angle KINO short.",
        "arguments": [
            {"name": "project_name", "description": "Short project identifier", "required": True},
            {"name": "srt_transcript", "description": "SRT subtitle/transcript text", "required": True},
        ],
    },
    {
        "name": "adapt_news_article",
        "description": "Adapt a news article into a fact-locked 9:16 vertical KINO editorial short.",
        "arguments": [
            {"name": "project_name", "description": "Short project identifier", "required": True},
            {"name": "article_text", "description": "News article text or markdown", "required": True},
        ],
    },
    {
        "name": "fix_kino_errors",
        "description": "Diagnose and automatically heal compiler errors in a KINO script.",
        "arguments": [
            {"name": "kino_source", "description": "Broken `.kino` source code", "required": True},
        ],
    },
]


class KinoToolchain:
    """High-level wrapper exposing all KINO Rust compiler & Python bridge capabilities to MCP."""

    def __init__(
        self,
        kino_bin: str | None = None,
        workspace_root: str | Path | None = None,
    ) -> None:
        self.workspace_root = Path(workspace_root).resolve() if workspace_root else _repo_root()
        self.kino_bin = discover_kino_bin(explicit=kino_bin, workspace_root=self.workspace_root)
        self.out_root = self.workspace_root / "out" / "mcp"

    def _run_kino(self, args: list[str]) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [self.kino_bin, *args],
            capture_output=True,
            text=True,
            check=False,
        )

    def _write_temp_source(
        self,
        tmp_dir: Path,
        source: str,
        filename: str = "inline.kino",
        prev_state_json: dict[str, Any] | None = None,
    ) -> Path:
        file_path = tmp_dir / filename
        file_path.write_text(source, encoding="utf-8")
        if prev_state_json is not None:
            state_rel = _find_imported_state_filename(source) or "prev.kino_state"
            state_path = tmp_dir / state_rel
            state_path.parent.mkdir(parents=True, exist_ok=True)
            state_path.write_text(json.dumps(prev_state_json, indent=2), encoding="utf-8")
        return file_path

    def list_tools(self) -> list[dict[str, Any]]:
        return TOOL_DEFINITIONS

    def list_resources(self) -> list[dict[str, Any]]:
        resources = [
            {
                "uri": "kino://cheat-sheet",
                "name": "KINO Language Cheat Sheet",
                "description": "Concise syntax, physical units, fidelity modes, and workflow reference for AI agents.",
                "mimeType": "text/markdown",
            },
            {
                "uri": "kino://spec",
                "name": "KINO v2.0-unified Specification",
                "description": "Full technical specification (SPEC.md).",
                "mimeType": "text/markdown",
            },
        ]
        examples_dir = self.workspace_root / "examples"
        if examples_dir.exists():
            for p in sorted(examples_dir.glob("*.kino")):
                resources.append(
                    {
                        "uri": f"kino://examples/{p.name}",
                        "name": f"Example: {p.name}",
                        "description": f"Reference KINO example file ({p.name}).",
                        "mimeType": "text/plain",
                    }
                )
        return resources

    def read_resource(self, uri: str) -> dict[str, Any]:
        if uri == "kino://cheat-sheet":
            return {"uri": uri, "mimeType": "text/markdown", "text": KINO_CHEAT_SHEET}
        if uri == "kino://spec":
            spec_path = self.workspace_root / "SPEC.md"
            text = spec_path.read_text(encoding="utf-8") if spec_path.exists() else KINO_CHEAT_SHEET
            return {"uri": uri, "mimeType": "text/markdown", "text": text}
        if uri.startswith("kino://examples/"):
            name = uri.removeprefix("kino://examples/")
            if "/" in name or "\\" in name or ".." in name:
                raise ValueError(f"Invalid example resource name: {name}")
            ex_path = self.workspace_root / "examples" / name
            if not ex_path.exists():
                raise FileNotFoundError(f"Example not found: {name}")
            return {"uri": uri, "mimeType": "text/plain", "text": ex_path.read_text(encoding="utf-8")}
        raise FileNotFoundError(f"Unknown resource URI: {uri}")

    def list_prompts(self) -> list[dict[str, Any]]:
        return PROMPT_DEFINITIONS

    def get_prompt(self, name: str, arguments: dict[str, Any] | None = None) -> dict[str, Any]:
        args = arguments or {}
        if name == "direct_from_story":
            pname = args.get("project_name", "Story_Pilot")
            story = args.get("story_text", "")
            text = (
                f"Use the `kino_direct` tool with mode='folklore', project_name='{pname}', "
                f"and the following story text as `content`. Summarize the generated `.kino` script, "
                f"`plan_hash`, and previz paths.\n\n{story}"
            )
        elif name == "dramatize_amateur_video":
            pname = args.get("project_name", "Amateur_Short")
            srt = args.get("srt_transcript", "")
            text = (
                f"Use the `kino_direct` tool with mode='amateur', project_name='{pname}', "
                f"and the following SRT transcript as `content`. Report dead air trimmed, shots created, "
                f"and the previz HTML path.\n\n{srt}"
            )
        elif name == "adapt_news_article":
            pname = args.get("project_name", "News_Brief_60s")
            article = args.get("article_text", "")
            text = (
                f"Use the `kino_direct` tool with mode='editorial', project_name='{pname}', "
                f"dual_release=false, primary_aspect='9:16', and the following article as `content`. "
                f"Keep `Editorial_FactLock` enabled.\n\n{article}"
            )
        elif name == "fix_kino_errors":
            src = args.get("kino_source", "")
            text = (
                "Call `kino_heal` on the following `.kino` source code, verify it passes `kino_check`, "
                "and explain every repair made.\n\n```kino\n" + src + "\n```"
            )
        else:
            raise KeyError(f"Unknown prompt: {name}")
        return {
            "description": f"KINO prompt template: {name}",
            "messages": [{"role": "user", "content": {"type": "text", "text": text}}],
        }

    def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> dict[str, Any]:
        args = arguments or {}
        dispatch = {
            "kino_language_guide": self._tool_language_guide,
            "kino_check": self._tool_check,
            "kino_heal": self._tool_heal,
            "kino_fmt": self._tool_fmt,
            "kino_plan": self._tool_plan,
            "kino_diff": self._tool_diff,
            "kino_previz": self._tool_previz,
            "kino_direct": self._tool_direct,
            "kino_build": self._tool_build,
            "kino_verify_publish": self._tool_verify_publish,
            "kino_analyze_retention": self._tool_analyze_retention,
        }
        handler = dispatch.get(name)
        if handler is None:
            raise KeyError(f"Unknown tool: {name}")
        return handler(args)

    def _tool_language_guide(self, _args: dict[str, Any]) -> dict[str, Any]:
        return {
            "version": "2.0-unified",
            "kino_bin": self.kino_bin,
            "guide": KINO_CHEAT_SHEET,
        }

    def _tool_check(self, args: dict[str, Any]) -> dict[str, Any]:
        source = args.get("source")
        file_path = args.get("file_path")
        allow_gaps = bool(args.get("allow_shot_gaps", False))
        strict_canon = bool(args.get("strict_canon", False))
        prev_state = args.get("prev_state_json")
        if source is not None:
            with tempfile.TemporaryDirectory(prefix="kino_check_") as td:
                path = self._write_temp_source(Path(td), source, prev_state_json=prev_state)
                cmd = ["check", str(path), "--format", "json"]
                if allow_gaps:
                    cmd.append("--allow-shot-gaps")
                if strict_canon:
                    cmd.append("--strict-canon")
                proc = self._run_kino(cmd)
                return _parse_json_stdout(proc.stdout, proc.stderr, proc.returncode)
        if not file_path:
            raise ValueError("Provide either `source` or `file_path`.")
        cmd = ["check", str(file_path), "--format", "json"]
        if allow_gaps:
            cmd.append("--allow-shot-gaps")
        if strict_canon:
            cmd.append("--strict-canon")
        proc = self._run_kino(cmd)
        return _parse_json_stdout(proc.stdout, proc.stderr, proc.returncode)

    def _tool_heal(self, args: dict[str, Any]) -> dict[str, Any]:
        source = args.get("source")
        file_path = args.get("file_path")
        policy = str(args.get("continuity_policy", "transition"))
        max_attempts = int(args.get("max_attempts", 6))
        prev_state = args.get("prev_state_json")

        if source is not None:
            with tempfile.TemporaryDirectory(prefix="kino_heal_") as td:
                path = self._write_temp_source(Path(td), source, prev_state_json=prev_state)
                report = heal_kino_file(
                    path,
                    kino_bin=self.kino_bin,
                    max_attempts=max_attempts,
                    continuity_policy=policy,
                )
                return {
                    "ok": report.ok,
                    "attempts": report.attempts,
                    "repairs": [r.__dict__ for r in report.repairs],
                    "remaining_diagnostics": report.remaining_diagnostics,
                    "healed_source": path.read_text(encoding="utf-8"),
                }
        if not file_path:
            raise ValueError("Provide either `source` or `file_path`.")
        target = Path(file_path)
        report = heal_kino_file(
            target,
            kino_bin=self.kino_bin,
            max_attempts=max_attempts,
            continuity_policy=policy,
        )
        return {
            "ok": report.ok,
            "file_path": str(target),
            "attempts": report.attempts,
            "repairs": [r.__dict__ for r in report.repairs],
            "remaining_diagnostics": report.remaining_diagnostics,
            "healed_source": target.read_text(encoding="utf-8") if target.exists() else "",
        }

    def _tool_fmt(self, args: dict[str, Any]) -> dict[str, Any]:
        source = args.get("source")
        file_path = args.get("file_path")
        write = bool(args.get("write", False))
        if source is not None:
            with tempfile.TemporaryDirectory(prefix="kino_fmt_") as td:
                path = self._write_temp_source(Path(td), source)
                proc = self._run_kino(["fmt", str(path)])
                if proc.returncode != 0:
                    raise RuntimeError(proc.stderr.strip() or proc.stdout.strip())
                return {"status": "OK", "formatted_source": proc.stdout}
        if not file_path:
            raise ValueError("Provide either `source` or `file_path`.")
        cmd = ["fmt", *(["--write"] if write else []), str(file_path)]
        proc = self._run_kino(cmd)
        if proc.returncode != 0:
            raise RuntimeError(proc.stderr.strip() or proc.stdout.strip())
        formatted = Path(file_path).read_text(encoding="utf-8") if write else proc.stdout
        return {"status": "OK", "file_path": str(file_path), "written": write, "formatted_source": formatted}

    def _tool_plan(self, args: dict[str, Any]) -> dict[str, Any]:
        source = args.get("source")
        file_path = args.get("file_path")
        emit_state = bool(args.get("emit_state", False))
        prev_state = args.get("prev_state_json")
        include_plan = bool(args.get("include_plan", True))
        explicit_out = args.get("out_path")

        with tempfile.TemporaryDirectory(prefix="kino_plan_") as td:
            if source is not None:
                kino_path = self._write_temp_source(Path(td), source, prev_state_json=prev_state)
            elif file_path:
                kino_path = Path(file_path)
            else:
                raise ValueError("Provide either `source` or `file_path`.")

            plan_out = Path(explicit_out) if explicit_out else (self.out_root / "plans" / f"{kino_path.stem}.render_plan.json")
            plan_out.parent.mkdir(parents=True, exist_ok=True)
            cmd = ["plan", str(kino_path), "--out", str(plan_out), "--format", "json"]
            if emit_state:
                cmd.append("--emit-state")
            proc = self._run_kino(cmd)
            summary = _parse_json_stdout(proc.stdout, proc.stderr, proc.returncode)
            if proc.returncode != 0:
                return summary
            if include_plan and plan_out.exists():
                summary["render_plan"] = json.loads(plan_out.read_text(encoding="utf-8"))
            return summary

    def _tool_diff(self, args: dict[str, Any]) -> dict[str, Any]:
        base_plan = args.get("base_plan_path")
        next_plan = args.get("next_plan_path")
        base_src = args.get("base_source")
        next_src = args.get("next_source")

        with tempfile.TemporaryDirectory(prefix="kino_diff_") as td:
            td_path = Path(td)
            if base_src is not None and next_src is not None:
                b_kino = self._write_temp_source(td_path, base_src, filename="base.kino")
                n_kino = self._write_temp_source(td_path, next_src, filename="next.kino")
                b_out = td_path / "base_plan.json"
                n_out = td_path / "next_plan.json"
                p1 = self._run_kino(["plan", str(b_kino), "--out", str(b_out), "--format", "json"])
                if p1.returncode != 0:
                    return _parse_json_stdout(p1.stdout, p1.stderr, p1.returncode)
                p2 = self._run_kino(["plan", str(n_kino), "--out", str(n_out), "--format", "json"])
                if p2.returncode != 0:
                    return _parse_json_stdout(p2.stdout, p2.stderr, p2.returncode)
                base_plan, next_plan = str(b_out), str(n_out)

            if not base_plan or not next_plan:
                raise ValueError("Provide either (base_plan_path, next_plan_path) or (base_source, next_source).")
            proc = self._run_kino(["diff", str(base_plan), str(next_plan), "--format", "json"])
            return _parse_json_stdout(proc.stdout, proc.stderr, proc.returncode)

    def _tool_previz(self, args: dict[str, Any]) -> dict[str, Any]:
        source = args.get("source")
        input_path = args.get("input_path")
        out_dir = Path(args["out_dir"]) if args.get("out_dir") else (self.out_root / "previz")
        out_dir.mkdir(parents=True, exist_ok=True)

        if source is not None:
            with tempfile.TemporaryDirectory(prefix="kino_previz_") as td:
                path = self._write_temp_source(Path(td), source)
                res = generate_previz(path, out_dir, kino_bin=self.kino_bin)
        elif input_path:
            res = generate_previz(input_path, out_dir, kino_bin=self.kino_bin)
        else:
            raise ValueError("Provide either `source` or `input_path`.")

        return {
            "status": "OK",
            "project_id": res.project_id,
            "plan_hash": res.plan_hash,
            "shots": res.shots,
            "targets": res.targets,
            "manifest_path": str(res.manifest_path),
            "storyboard_svg_path": str(res.storyboard_svg_path),
            "html_player_path": str(res.html_player_path),
        }

    def _tool_direct(self, args: dict[str, Any]) -> dict[str, Any]:
        mode = str(args["mode"])
        project_name = _safe_slug(str(args["project_name"]))
        content = args.get("content")
        input_path = args.get("input_path")
        video_uri = str(args.get("video_uri") or f"{project_name.lower()}.mp4")
        images = list(args.get("images") or [])
        provenance = str(args.get("provenance") or "Public_Domain_Folklore")
        target_dur = int(args.get("target_duration_s") or 60)
        dual_release = bool(args.get("dual_release", True))
        primary_aspect = str(args.get("primary_aspect") or "16:9")
        out_dir = Path(args["out_dir"]) if args.get("out_dir") else (self.out_root / project_name)
        out_dir.mkdir(parents=True, exist_ok=True)

        with tempfile.TemporaryDirectory(prefix="kino_direct_") as td:
            td_path = Path(td)
            resolved_input: Path | None = Path(input_path) if input_path else None
            if content is not None and mode != "pattern_only":
                ext = ".srt" if mode == "amateur" else (".txt" if mode == "wayang" else ".md")
                resolved_input = td_path / f"input{ext}"
                resolved_input.write_text(content, encoding="utf-8")

            if mode == "folklore":
                if not resolved_input:
                    raise ValueError("`folklore` mode requires `content` or `input_path`.")
                manifest = ingest_literary_text(resolved_input, provenance=provenance, target_duration_s=target_dur)
            elif mode == "editorial":
                if not resolved_input:
                    raise ValueError("`editorial` mode requires `content` or `input_path`.")
                manifest = ingest_editorial_article(resolved_input, image_paths=images, target_duration_s=target_dur)
            elif mode == "amateur":
                manifest = ingest_amateur_video(
                    video_uri,
                    transcript_path=resolved_input,
                    target_duration_s=target_dur,
                    use_whisper=bool(args.get("use_whisper", False)),
                )
            elif mode == "wayang":
                if not resolved_input:
                    raise ValueError("`wayang` mode requires `content` or `input_path`.")
                manifest = ingest_wayang_marathon(video_uri, resolved_input, clip_duration_s=target_dur)
            elif mode == "pattern_only":
                if content:
                    beats = json.loads(content)
                elif resolved_input:
                    beats = json.loads(resolved_input.read_text(encoding="utf-8"))
                else:
                    beats = [
                        {"duration_ms": 3000, "tension": 0.9, "camera_grammar": "Dolly_In"},
                        {"duration_ms": 5000, "tension": 0.7, "camera_grammar": "Crane_Slow"},
                        {"duration_ms": 4000, "tension": 0.95, "camera_grammar": "Shoulder_Sway"},
                    ]
                manifest = ingest_pattern_only(beats, original_title=project_name)
            else:
                raise ValueError(f"Unsupported mode: {mode}")

            opts = DirectorOptions(
                project_name=project_name,
                dual_release=dual_release,
                primary_aspect=primary_aspect,
                prev_state_path=args.get("prev_state_path"),
                export_state_path=args.get("export_state_path"),
                armor_state=str(args.get("armor_state") or "Default"),
                lighting_mood=str(args.get("lighting_mood") or "Night_Storm"),
            )
            res = direct_and_compile(
                manifest=manifest,
                options=opts,
                out_dir=out_dir,
                kino_bin=self.kino_bin,
                emit_state=bool(args.get("export_state_path")),
            )

        return {
            "status": "OK",
            "mode": mode,
            "project_name": res.project_name,
            "plan_hash": res.plan_hash,
            "kino_path": str(res.kino_path),
            "kino_source": res.kino_path.read_text(encoding="utf-8"),
            "plan_path": str(res.plan_path),
            "state_path": str(res.state_path) if res.state_path else None,
            "ingest_metadata": manifest.metadata,
            "previz": {
                "shots": res.previz.shots,
                "targets": res.previz.targets,
                "manifest_path": str(res.previz.manifest_path),
                "storyboard_svg_path": str(res.previz.storyboard_svg_path),
                "html_player_path": str(res.previz.html_player_path),
            },
            "heal_report": {
                "ok": res.heal_report.ok,
                "attempts": res.heal_report.attempts,
                "repairs": [r.__dict__ for r in res.heal_report.repairs],
            },
        }

    def _tool_build(self, args: dict[str, Any]) -> dict[str, Any]:
        plan_path = args.get("plan_path")
        source = args.get("source")
        gpu_sku = str(args.get("gpu_sku") or "RTX_4090")
        backend_name = str(args.get("backend") or "stub")
        captions_ass = args.get("captions_ass")
        keyframes = list(args.get("keyframes") or [])
        dry_run = bool(args.get("dry_run", False))
        store_dir = Path(args["store_dir"]) if args.get("store_dir") else (self.workspace_root / ".kino_cache")
        out_dir = Path(args["out_dir"]) if args.get("out_dir") else (self.out_root / "builds")

        if source is not None and not plan_path:
            planned = self._tool_plan({"source": source, "include_plan": True})
            if planned.get("status") != "OK":
                return planned
            plan = planned["render_plan"]
        elif plan_path:
            plan = load_render_plan(plan_path)
        else:
            raise ValueError("Provide either `plan_path` or `source`.")

        store = ContentAddressedStore(store_dir)
        backend = create_render_backend(
            backend_name,
            out_dir=out_dir,
            color_space=str(plan.get("color_space", "ACEScg")),
            captions_ass=captions_ass,
            keyframes=keyframes,
            dry_run=dry_run,
        )
        scheduler = ScaleToZeroScheduler(store=store, gpu_sku=gpu_sku)
        result = scheduler.execute_plan(plan, out_dir=out_dir, backend=backend)
        return json.loads(result.to_json())

    def _tool_verify_publish(self, args: dict[str, Any]) -> dict[str, Any]:
        plan_path = args["plan_path"]
        manifest_path = args["manifest_path"]
        ledger_path = args.get("ledger_path")
        queue_path = args.get("queue_path")
        title_en = args.get("title_en")

        if queue_path and title_en:
            eff_ledger = ledger_path or str(Path(queue_path).parent / "release_ledger.json")
            item = verify_and_enqueue_release(
                plan_path=plan_path,
                manifest_path=manifest_path,
                ledger_path=eff_ledger,
                queue_path=queue_path,
                title_en=str(title_en),
                platform=str(args.get("platform") or "youtube_official_api"),
                tags=list(args.get("tags") or []),
                kino_bin=self.kino_bin,
            )
            return {
                "status": "OK",
                "enqueued": True,
                "idempotency_key": item.idempotency_key,
                "queue_path": str(queue_path),
                "ledger_path": eff_ledger,
            }

        cmd = ["verify-publish", "--plan", str(plan_path), "--manifest", str(manifest_path), "--format", "json"]
        if ledger_path:
            cmd.extend(["--ledger", str(ledger_path)])
        proc = self._run_kino(cmd)
        return _parse_json_stdout(proc.stdout, proc.stderr, proc.returncode)

    def _tool_analyze_retention(self, args: dict[str, Any]) -> dict[str, Any]:
        fb = analyze_retention_telemetry(
            RetentionTelemetry(
                episode_id=str(args["episode_id"]),
                platform=str(args.get("platform") or "youtube_shorts"),
                views=int(args["views"]),
                hook_3s_hold_rate=float(args["hook_3s_hold_rate"]),
                avg_view_percentage=float(args["avg_view_percentage"]),
                sharpest_dropoff_ms=int(args["sharpest_dropoff_ms"]) if args.get("sharpest_dropoff_ms") is not None else None,
            )
        )
        return {
            "episode_id": fb.episode_id,
            "tighten_hook_to_ms": fb.tighten_hook_to_ms,
            "cut_pace_multiplier": fb.cut_pace_multiplier,
            "boost_climax_tension": fb.boost_climax_tension,
            "recommendations": fb.recommendations,
        }
