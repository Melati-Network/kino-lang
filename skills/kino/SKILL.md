---
name: kino
description: Use the KINO deterministic cinematic programming language, Rust compiler, 3D previz engine, pluggable render backends, and MCP server to turn raw `.mp4` videos, stories, news articles, transcripts, stage performances, or viral pacing patterns into validated `.kino` scripts, SHA-256 RenderPlans, multi-ratio storyboards, OpenUSD scenes, playable FFmpeg MP4s, and lockstep-verified release manifests.
---

# KINO Cinematic Language & MCP Skill

Use this skill whenever the user asks to write, validate, repair, format, compile, diff, preview, render, or publish cinematic video scripts using **KINO** (`.kino`), or wants to transform raw content (raw `.mp4` footage, stories, folklore, news articles, SRT transcripts, stage transcripts, or viral pacing beats) into a structured cinematic plan.

## Connected MCP Tools

When the `kino` MCP server is connected, prefer calling the tools directly:

1. **`kino_language_guide`** — Call first when authoring custom `.kino` code from scratch to confirm syntax, mandatory physical units (`mm`, `s`, `fps`, `K`, `EV`, `LUFS`, `f/`), fidelity modes, and camera rigs.
2. **`kino_direct`** — Best one-shot entry point for raw inputs (`mode`: `folklore`, `editorial`, `amateur`, `wayang`, `pattern_only`). In `amateur` mode, passing a real local `.mp4` path via `video_uri` with no `content`/`input_path` triggers automatic FFmpeg visual scene-cut & silence dead-air trimming (optional `use_whisper: true`). Produces a self-healed `.kino` script, `render_plan.json`, `storyboard.svg`, and interactive 3D `previz_player.html`.
3. **`kino_check`** — Validate inline `source` or a `file_path` (supports `strict_canon: true` to enforce external `canon` files and `import` resolution). Returns structured JSON diagnostics (`E_CONTINUITY_MISMATCH`, `E_INVALID_TIMELINE_RANGE`, `E_TIMELINE_OVERLAP`, `E_TIMELINE_GAP`, `E_INVALID_PHYSICAL_UNIT`, `E_FIDELITY_VIOLATION`, `E_MISSING_CANON_FILE`, `E_UNKNOWN_CANON_ENTITY`).
4. **`kino_heal`** — Automatically repair compiler errors in `.kino` code (`continuity_policy`: `"transition"` or `"inherit"`).
5. **`kino_fmt`** — Canonically format `.kino` code while preserving `//` and `/* */` comments without changing its semantic `plan_hash`.
6. **`kino_plan`** — Compile `.kino` code into a deterministic SHA-256 `render_plan.json`.
7. **`kino_diff`** — Compare two RenderPlans (or two inline `.kino` scripts) to report reused cached nodes vs invalidated passes and cache hit ratio.
8. **`kino_previz`** — Generate `previz_manifest.json`, `storyboard.svg`, and `previz_player.html` with `2.39:1`, `16:9`, and `9:16` safe zones.
9. **`kino_build`** — Execute incremental DAG passes through the Scale-to-Zero Worker, SHA-256 Content-Addressed Store, OpenUSD (`.usda`), and pluggable `backend`:
   - `"stub"` (default): fast DAG/USD manifests
   - `"ffmpeg"`: playable H.264/AAC `-14LUFS` `.mp4` (with optional `captions_ass` and `keyframes`)
   - `"blender"`: deterministic Blender 4.x OpenUSD render script (supports `dry_run: true`)
   - `"fal"` / `"veo"` / `"runway"`: cloud video API adapters using `FAL_KEY` / `GEMINI_API_KEY` / `RUNWAYML_API_SECRET` (supports `dry_run: true`)
10. **`kino_verify_publish`** — Enforce strict cryptographic lockstep (`plan_hash` & `target_hash`) and duplicate-publish checks before enqueuing to `release_queue.json`.
11. **`kino_analyze_retention`** — Convert audience retention analytics into hook and cut-pace tuning recommendations for the next episode.

## Non-Negotiable Rules

- **Always attach physical units** to optics, time, color temperature, and loudness (`35mm`, `f/1.8`, `24fps`, `4800K`, `-14LUFS`). Never leave bare numbers on unit-typed fields.
- **Keep `keep_facts: true`** whenever using `Editorial_FactLock` or `Strict_Doc` on news or documentary content.
- **Respect cross-episode continuity**: when changing state from `PrevState`, either inherit the prior value or declare an explicit `transition <field> from "<old>" to "<new>" reason "<why>"`.
- **Never skip validation**: always finish with `kino_check` returning `"status": "OK"` before sharing generated `.kino` code.
- **Be honest about render backends**: `ffmpeg` produces local H.264/AAC `.mp4` outputs (with optional animated keyframe stills); photorealistic live-action generation requires `blender` or a live cloud video API (`fal`, `veo`, `runway`) with its API key env var set.

## CLI Fallback (When MCP Is Not Connected)

If MCP tools are unavailable in the session, run the repository commands directly:
- `kino check <file.kino> --strict-canon --format json`
- `kino plan <file.kino> --out target/plan.json`
- `kino previz <file.kino> --out target/previz`
- `python3 -m python_bridges.director_agent auto_media --video <clip.mp4> --name <Project> --out-dir out/<project>`
- `python3 -m python_bridges.neural_renderer build --plan target/plan.json --out-dir out/render --backend ffmpeg`
