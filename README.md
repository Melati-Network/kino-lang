# KINO (`kino-lang`)

> **Deterministic Cinematic Programming Language, Autonomous Compiler & Universal Dramatic Video Ecosystem**

KINO mengubah sumber mentah apa pun — rekaman amatir, pertunjukan panjang seperti wayang kulit, artikel berita + gambar pendukung, hingga cerita rakyat/novel — menjadi representasi sinematik deklaratif (`.kino`) yang diverifikasi di CPU sebelum menyentuh GPU *worker*.

## Fitur Lengkap Fase 1–4 (Tersedia Sekarang)

- **`kino-diagnostic`** — Skema diagnostik JSON terstruktur (`E_CONTINUITY_MISMATCH`, `E_INVALID_TIMELINE_RANGE`, `E_TIMELINE_OVERLAP`, `E_INVALID_PHYSICAL_UNIT`, `E_LOCKSTEP_HASH_MISMATCH`, `E_DUPLICATE_PUBLISH`, dll.) untuk *self-healing loop* agen AI.
- **`kino-lexer-parser`** — Lexer & recursive-descent parser untuk grammar KINO (`film`, `episode`, `canon`, `localization`, `master_targets`, `source`, `dramaturgy`, `adapt_window`, `sequence`, `shot`, `state`, `transition`, `import`, `export state`) dengan `Span` baris/kolom akurat dan *arena AST*.
- **`kino-typecheck`** — Validasi satuan fisik (`mm`, `ms`, `s`, `fps`, `K`, `EV`, `LUFS`, `dBTP`, `f/`, `m`, `cm`, `deg`, `m/s`, `kHz`), solver *timeline* (rentang, *overlap*, *gap*, batas durasi), kontrak `fidelity`, dan pemeriksaan kontinuitas `StateSnapshot` lintas-episode.
- **`kino-dag`** — Lowering ke DAG deterministik dengan content-addressed SHA-256 hash per node/shot/target (`render_plan.json`), *Non-Destructive Edit Ledger*, serta mesin **DAG Cache Diff** (`diff_plans`) untuk menghitung *cache hit ratio*.
- **`kino-publish`** — Verifikasi *strict lockstep* antara `plan_hash` dan manifes artefak hasil GPU *worker*, *Release Ledger*, dan proteksi `E_DUPLICATE_PUBLISH`.
- **`kino-fmt`** *(Fase 2)* — Formatter kanonik idempoten untuk menjaga gaya `.kino` tetap konsisten, hemat token LLM, dan tidak mengubah `plan_hash`.
- **`kino-previz`** *(Fase 2)* — Headless local previz engine yang menghasilkan `previz_manifest.json` (FOV optik & safe-zone `2.39:1` / `16:9` / `9:16`), contact-sheet `storyboard.svg`, dan `previz_player.html` (3D wireframe camera-rig player interaktif).
- **`kino-cli`** — Antarmuka baris perintah `kino` (`check`, `plan`, `fmt`, `diff`, `previz`, `verify-publish`, `emit-state`).
- **`python_bridges/`** *(Fase 3 & 4)*:
  - `ingest_engine`: ekstraksi universal (amatir + SRT, wayang kulit + HITL override, berita editorial `Editorial_FactLock`, cerita rakyat/literatur, dan *pattern-only* viral pacing).
  - `director_agent`: sintesis `.kino` multi-shot + `DiagnosticAutoHealer` *self-healing compiler loop*.
  - `previz_engine`: wrapper previz + generator perintah FFmpeg animatic.
  - `neural_renderer`: `ContentAddressedStore` SHA-256, `OpenUsdHybridBackend` (`.usda` + 3DGS/relight/lip-sync/ACEScg), dan `ScaleToZeroScheduler` (worker GPU otomatis kembali ke `SCALED_TO_ZERO`).
  - `growth_agent`: glosarium budaya ID→EN, caption `.srt`/`.ass` patuh *safe-zone* `9:16`, lockstep `release_queue.json`, dan *retention telemetry feedback loop*.

## Quick Start

```bash
# Jalankan seluruh test Rust + Python bridges
cargo test --workspace
pytest python_bridges/tests -v

# Cek validitas satu berkas .kino (output JSON untuk AI self-healing loop)
cargo run -p kino-cli -- check examples/amatir_dramatize.kino --format json

# Format kanonik & verifikasi idempotensi
cargo run -p kino-cli -- fmt examples/ep_002_sumpah_bima.kino

# Hasilkan render_plan.json deterministik dengan Merkle/SHA-256 hash
cargo run -p kino-cli -- plan examples/ep_002_sumpah_bima.kino --out target/plan.json

# Bandingkan 2 render_plan.json untuk melihat cache hit ratio DAG
cargo run -p kino-cli -- diff target/plan_v1.json target/plan_v2.json

# Generate local headless previz (manifest + storyboard.svg + interactive 3D previz_player.html)
cargo run -p kino-cli -- previz examples/ep_002_sumpah_bima.kino --out target/previz

# Fase 3: Ingest -> sintesis .kino -> self-heal -> plan -> previz otomatis (contoh cerita rakyat)
python3 -m python_bridges.director_agent --kino-bin target/debug/kino \
  folklore --text examples/inputs/cerita_rakyat_rawa_pening.md --name Rawa_Pening_Ep01 --out-dir out/rawa_pening

# Fase 4: Eksekusi RenderPlan secara inkremental di Scale-to-Zero Worker + Content-Addressed Store
python3 -m python_bridges.neural_renderer build \
  --plan out/rawa_pening/render_plan.json --store .kino_cache --out-dir out/render --gpu-sku RTX_4090
```

## Struktur Workspace

```text
kino-lang/
├── SPEC.md
├── Cargo.toml
├── crates/
│   ├── kino-diagnostic/
│   ├── kino-lexer-parser/
│   ├── kino-typecheck/
│   ├── kino-dag/
│   ├── kino-publish/
│   ├── kino-fmt/
│   ├── kino-previz/
│   └── kino-cli/
├── python_bridges/
│   ├── ingest_engine/
│   ├── director_agent/
│   ├── previz_engine/
│   ├── neural_renderer/
│   └── growth_agent/
└── examples/
    ├── canon_mahabharata.kino
    ├── ep_001_pembuka.kino
    ├── ep_001_pembuka.kino_state
    ├── ep_002_sumpah_bima.kino
    ├── amatir_dramatize.kino
    ├── editorial_news.kino
    └── folklore_rawa_pening.kino
```

Lihat [SPEC.md](SPEC.md) untuk spesifikasi lengkap arsitektur KINO v2.0-unified.
