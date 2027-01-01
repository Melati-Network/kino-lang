# KINO Complete Beginner-to-Pro Tutorial

This tutorial walks you through **everything KINO does**, step by step, in plain English. By the end you will be able to write `.kino` scripts, auto-heal errors, inspect interactive 3D previz storyboards, maintain continuity across episodes, execute incremental DAG builds, and let **Gemini, Antigravity (AGY), Claude, ChatGPT, or Cursor** call KINO automatically via MCP.

---

## What Is KINO (and What Is It Not)?

Think of film production as two halves:
1. **The Brain (KINO):** Language, compiler, script supervisor, continuity lock, camera/lens validator, cache planner, and publishing lockstep guard.
2. **The Pixels (Render Backends):** External 3D renderers (OpenUSD / Blender / Unreal) or video AI APIs (Veo, Kling, Runway, Wan 2.1) that read KINO's `render_plan.json` to render final moving pixels.

KINO guarantees **structure, physical accuracy, multi-episode continuity, and cache efficiency** before you ever spend money on GPU compute.

---

## Step 1: Install in 2 Minutes

### Prerequisites
- **Git**
- **Rust (`cargo`)** — install via [rustup.rs](https://rustup.rs)
- **Python 3.10+** (zero extra `pip` packages needed!)
- *(Optional)* **FFmpeg** if you want local animatic `.mp4` assembly

### Clone & Build
```bash
git clone https://github.com/Melati-Network/kino-lang.git
cd kino-lang

# Build the fast Rust compiler binary (release mode)
cargo build --release

# (Optional) Install convenient CLI shortcuts: kino-mcp, kino-director, kino-worker
pip install -e .
```

The compiled compiler binary lives at:
- **Linux / macOS:** `./target/release/kino`
- **Windows:** `.\target\release\kino.exe`

Verify everything works:
```bash
cargo test --workspace
```

---

## Step 2: Your First `.kino` Script

Create a file named `my_first_film.kino`:

```kino
film "Rainy_Alley_Chase" (format: 16:9, fps: 24fps, color: ACEScg) {
    source Raw = ingest_video("alley_phone_clip.mp4") {
        mode: Amateur_Footage,
        extract: [transcript_with_emotion, motion_beats, audio_stems]
    }

    dramaturgy Plan = ai_script_from(Raw) {
        arc: ThreeAct_Short(target: 60s),
        fidelity: Stylized_Cinema,
        keep_facts: true,
        hook_at: 0.0s .. 3.0s
    }

    sequence Pursuit [0.0s .. 14.0s] from Plan {
        lighting: Relight(mood: "neon_rain", temp: 4600K),
        audio: [dialogue_clean(-14LUFS), rain_ambience]
        shot Wide_Establish [0.0s .. 5.0s]: camera(24mm, f/4.0, rig: Crane_Slow);
        shot Hero_Sprint [5.0s .. 10.0s]: camera(50mm, f/1.8, rig: Dolly_In, height: 0.7m);
        shot OTS_Reveal [10.0s .. 14.0s]: camera(85mm, f/2.0, rig: Shoulder_Sway(0.05));
    }
}
```

### Mandatory Physical Units Cheat Sheet
KINO rejects unitless or physically impossible numbers on typed parameters:

| Category | Valid Units | Example |
| :--- | :--- | :--- |
| Time & Rate | `ms`, `s`, `fps`, `00h10m00s` | `90s`, `450ms`, `24fps` |
| Optics | `mm`, `f/<n>`, `deg` | `35mm`, `f/1.8`, `180deg` |
| Space & Motion | `m`, `cm`, `m/s` | `0.7m`, `188cm`, `4.5m/s` |
| Light & Color | `K` (1000–20000), `EV` (-12..+12) | `3600K`, `+1.5EV` |
| Audio | `LUFS` (-70..0), `dBTP` (≤ 0), `kHz` | `-14LUFS`, `-1.0dBTP`, `48kHz` |

---

## Step 3: Check, Auto-Heal, Format & Compile

```bash
# 1. Validate with structured JSON diagnostics (built for AI self-healing loops)
./target/release/kino check my_first_film.kino --format json

# 2. If you have a broken draft, let the autonomous healer fix units, timelines, fidelity & continuity
python3 -m python_bridges.director_agent --kino-bin ./target/release/kino \
  heal --file broken_draft.kino

# 3. Canonically format your script (idempotent; preserves plan_hash)
./target/release/kino fmt --write my_first_film.kino

# 4. Compile into a deterministic, SHA-256 content-addressed RenderPlan
./target/release/kino plan my_first_film.kino --out out/plan_v1.json
```

---

## Step 4: Inspect Interactive 3D Previz & Multi-Ratio Safe Zones

Generate a zero-dependency local previz bundle:

```bash
./target/release/kino previz out/plan_v1.json --out out/previz
```

This creates three files:
1. `out/previz/previz_manifest.json` — calculated 36mm sensor FOV, camera rig moves, Kelvin-to-RGB tint, and crop/safe-zone coordinates.
2. `out/previz/storyboard.svg` — dark-studio contact sheet comparing every shot across `2.39:1`, `16:9`, and `9:16`.
3. `out/previz/previz_player.html` — **open this in your browser** (Chrome, Safari, Edge, Firefox) to play/scrub animated 3D camera rigs, toggle **Rule of Thirds** and **Mobile 9:16 Safe Zones**, switch target aspect ratios live, and inspect every SHA-256 DAG node hash.

---

## Step 5: Save GPU Cost with Incremental DAG Diff

Change only the lighting temperature (e.g., `4600K` → `3400K`) in a copy `my_first_film_v2.kino`, then run:

```bash
./target/release/kino plan my_first_film_v2.kino --out out/plan_v2.json
./target/release/kino diff out/plan_v1.json out/plan_v2.json
```

KINO shows which nodes are **`CACHE_HIT`** (`ingest`, `camera_pass`, `audio_pass`) vs **`INVALIDATED`** (`shader_pass`, `composite`, `master_timeline`, `encode_target`) and reports the exact **cache hit ratio**.

---

## Step 6: Cross-Episode Continuity (`canon` + `.kino_state`)

In serialized projects (like `examples/ep_001_opening.kino` → `examples/ep_002_bimas_vow.kino`):

1. Episode 1 exports its ending state:
   ```kino
   state {
       armor_state: "Damaged_Cracked",
       lighting_mood: "Night_Storm"
   }
   export state -> "ep_001_opening.kino_state"
   ```
2. Episode 2 imports and enforces continuity:
   ```kino
   import state from "ep_001_opening.kino_state" as PrevState

   episode Clip_002_Bimas_Vow (target_duration: 90s, fps: 24fps, color: ACEScg) requires continuity(PrevState) {
       // Required if lighting_mood changes from Night_Storm to Crimson_Dawn:
       transition lighting_mood from "Night_Storm" to "Crimson_Dawn" reason "Time jump to dawn oath"
       state {
           armor_state: "Damaged_Cracked",
           lighting_mood: "Crimson_Dawn"
       }
       ...
   }
   ```
If you forget the `transition`, `kino check` immediately emits `E_CONTINUITY_MISMATCH` with the exact line, expected value, found value, and fix hint.

---

## Step 7: One-Shot Universal Ingest with the Director Agent

Turn raw content directly into a healed `.kino` script, `render_plan.json`, and 3D previz:

```bash
# Folklore / Novel chapter (records copyright provenance)
python3 -m python_bridges.director_agent --kino-bin ./target/release/kino \
  folklore --text examples/inputs/folklore_rawa_pening.md \
  --name Rawa_Pening_Ep01 --out-dir out/rawa_pening

# News article + anchor images (strict Editorial_FactLock)
python3 -m python_bridges.director_agent --kino-bin ./target/release/kino \
  editorial --article examples/inputs/port_logistics_article.md \
  --images harbor_dawn.jpg audit_document.jpg \
  --name Port_Audit_60s --out-dir out/news

# Amateur clip directly from raw .mp4 (NO SRT required — automatic FFmpeg scene cuts + silence trimming)
python3 -m python_bridges.director_agent --kino-bin ./target/release/kino \
  auto_media --video raw_phone_clip.mp4 \
  --name Raw_Clip_Auto --out-dir out/raw_clip

# Amateur clip + SRT transcript (trims dead air, scores dramatic tension)
python3 -m python_bridges.director_agent --kino-bin ./target/release/kino \
  amateur --video phone_clip.mp4 \
  --transcript examples/inputs/amateur_storm_transcript.srt \
  --name Midnight_Storm --out-dir out/amateur

# Multi-hour stage / wayang transcript (with continuity state export)
python3 -m python_bridges.director_agent --kino-bin ./target/release/kino \
  wayang --source stage_4h.mp4 \
  --transcript examples/inputs/wayang_kurusetra_transcript.txt \
  --export-state ep01.kino_state \
  --name Kurusetra_Ep01 --out-dir out/stage
```

---

## Step 8: Render Backends & Lockstep Publish Verification

`python_bridges.neural_renderer` supports **6 pluggable backends** (`stub`, `ffmpeg`, `blender`, `fal`, `veo`, `runway`):

```bash
# 1. Local playable H.264/AAC -14LUFS MP4 master (with optional .ass caption burn-in & keyframes)
python3 -m python_bridges.neural_renderer build \
  --plan out/rawa_pening/render_plan.json \
  --store .kino_cache \
  --out-dir out/render \
  --backend ffmpeg \
  --captions-ass out/captions.ass

# 2. Generate Blender 4.x Python script consuming KINO OpenUSD (.usda) camera scenes
python3 -m python_bridges.neural_renderer build \
  --plan out/rawa_pening/render_plan.json \
  --store .kino_cache \
  --out-dir out/blender \
  --backend blender --dry-run

# 3. Cloud video APIs (set FAL_KEY, GEMINI_API_KEY, or RUNWAYML_API_SECRET)
FAL_KEY="your-key" python3 -m python_bridges.neural_renderer build \
  --plan out/rawa_pening/render_plan.json \
  --store .kino_cache \
  --out-dir out/cloud \
  --backend fal

# 4. Verify strict lockstep before publishing (rejects stale or duplicate uploads)
./target/release/kino verify-publish \
  --plan out/rawa_pening/render_plan.json \
  --manifest out/render/Rawa_Pening_Ep01_mobile_short.manifest.json \
  --ledger out/release_ledger.json
```

---

## Step 9: Let Any AI Call KINO Automatically (MCP)

Instead of running CLI commands yourself, connect **Gemini CLI, Antigravity (AGY), Claude Desktop, Claude Code, ChatGPT, or Cursor** to the built-in KINO MCP server.

See **[docs/MCP_SETUP.md](MCP_SETUP.md)** for exact copy-paste setup instructions for every AI platform!

---

## Step 10: VS Code Extension & Live LSP (`kino-lsp`)

1. Build `kino-lsp`:
   ```bash
   cargo build --release -p kino-lsp
   ```
2. Install the VS Code extension from `editors/vscode-kino/` (see `editors/vscode-kino/README.md`).
3. Put `target/release/kino-lsp` on your `PATH` (or configure `kino.lsp.path` in VS Code) to get live diagnostics, comment-preserving formatting, autocompletion, and hover docs.
4. For strict cross-file canon checks in CI, run:
   ```bash
   ./target/release/kino check examples/folklore_rawa_pening.kino --strict-canon
   ```
