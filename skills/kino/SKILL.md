---
name: kino
description: Use the KINO deterministic cinematic programming language, Rust compiler, 3D previz engine, and MCP server to turn stories, news articles, amateur transcripts, stage performances, or viral pacing patterns into validated `.kino` scripts, SHA-256 RenderPlans, multi-ratio storyboards, OpenUSD scenes, and lockstep-verified release manifests.
---

# KINO Cinematic Language & MCP Skill

Use this skill whenever the user asks to write, validate, repair, format, compile, diff, preview, or publish cinematic video scripts using **KINO** (`.kino`), or wants to transform raw content (stories, folklore, news articles, SRT transcripts, stage transcripts, or viral pacing beats) into a structured cinematic plan.

## Connected MCP Tools

When the `kino` MCP server is connected, prefer calling the tools directly:

1. **`kino_language_guide`** — Call first when authoring custom `.kino` code from scratch to confirm syntax, mandatory physical units (`mm`, `s`, `fps`, `K`, `EV`, `LUFS`, `f/`), fidelity modes, and camera rigs.
2. **`kino_direct`** — Best one-shot entry point for raw inputs (`mode`: `folklore`, `editorial`, `amateur`, `wayang`, `pattern_only`). Produces a self-healed `.kino` script, `render_plan.json`, `storyboard.svg`, and interactive 3D `previz_player.html`.
3. **`kino_check`** — Validate inline `source` or a `file_path`. Returns structured JSON diagnostics (`E_CONTINUITY_MISMATCH`, `E_INVALID_TIMELINE_RANGE`, `E_TIMELINE_OVERLAP`, `E_TIMELINE_GAP`, `E_INVALID_PHYSICAL_UNIT`, `E_FIDELITY_VIOLATION`).
4. **`kino_heal`** — Automatically repair compiler errors in `.kino` code (`continuity_policy`: `"transition"` or `"inherit"`).
5. **`kino_fmt`** — Canonically format `.kino` code without changing its semantic `plan_hash`.
6. **`kino_plan`** — Compile `.kino` code into a deterministic SHA-256 `render_plan.json`.
7. **`kino_diff`** — Compare two RenderPlans (or two inline `.kino` scripts) to report reused cached nodes vs invalidated passes and cache hit ratio.
8. **`kino_previz`** — Generate `previz_manifest.json`, `storyboard.svg`, and `previz_player.html` with `2.39:1`, `16:9`, and `9:16` safe zones.
9. **`kino_build`** — Execute incremental DAG passes through the Scale-to-Zero GPU Worker, SHA-256 Content-Addressed Store, and OpenUSD (`.usda`) hybrid backend.
10. **`kino_verify_publish`** — Enforce strict cryptographic lockstep (`plan_hash` & `target_hash`) and duplicate-publish checks before enqueuing to `release_queue.json`.
11. **`kino_analyze_retention`** — Convert audience retention analytics into hook and cut-pace tuning recommendations for the next episode.

## Non-Negotiable Rules

- **Always attach physical units** to optics, time, color temperature, and loudness (`35mm`, `f/1.8`, `24fps`, `4800K`, `-14LUFS`). Never leave bare numbers on unit-typed fields.
- **Keep `keep_facts: true`** whenever using `Editorial_FactLock` or `Strict_Doc` on news or documentary content.
- **Respect cross-episode continuity**: when changing state from `PrevState`, either inherit the prior value or declare an explicit `transition <field> from "<old>" to "<new>" reason "<why>"`.
- **Never skip validation**: always finish with `kino_check` returning `"status": "OK"` before sharing generated `.kino` code.
- **Be honest about render backends**: KINO compiles deterministic direction, continuity, OpenUSD `.usda` scenes, and lockstep manifests. Generating photorealistic live-action moving pixels requires connecting a video AI or 3D GPU render backend behind `neural_renderer`.

## CLI Fallback (When MCP Is Not Connected)

If MCP tools are unavailable in the session, run the repository commands directly:
- `kino check <file.kino> --format json`
- `kino plan <file.kino> --out target/plan.json`
- `kino previz <file.kino> --out target/previz`
- `python3 -m python_bridges.director_agent folklore --text <story.md> --name <Project> --out-dir out/<project>`
