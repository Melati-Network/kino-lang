# KINO (`kino-lang`)

> **Deterministic Cinematic Programming Language, Autonomous Compiler & Universal Dramatic Video Ecosystem**

KINO mengubah sumber mentah apa pun — rekaman amatir, pertunjukan panjang seperti wayang kulit, artikel berita + gambar pendukung, hingga cerita rakyat/novel — menjadi representasi sinematik deklaratif (`.kino`) yang diverifikasi di CPU sebelum menyentuh GPU *worker*.

## Fitur Fase 1 (Tersedia Sekarang)

- **`kino-diagnostic`** — Skema diagnostik JSON terstruktur (`E_CONTINUITY_MISMATCH`, `E_INVALID_TIMELINE_RANGE`, `E_TIMELINE_OVERLAP`, `E_INVALID_PHYSICAL_UNIT`, dll.) untuk *self-healing loop* agen AI.
- **`kino-lexer-parser`** — Lexer & recursive-descent parser untuk grammar KINO (`film`, `episode`, `canon`, `localization`, `master_targets`, `source`, `dramaturgy`, `adapt_window`, `sequence`, `shot`, `state`, `transition`, `import`, `export state`) dengan `Span` baris/kolom akurat dan *arena AST*.
- **`kino-typecheck`** — Validasi satuan fisik (`mm`, `ms`, `s`, `fps`, `K`, `EV`, `LUFS`, `dBTP`, `f/`, `m`, `cm`, `deg`, `m/s`, `kHz`), solver *timeline* (rentang, *overlap*, *gap*, batas durasi), kontrak `fidelity`, dan pemeriksaan kontinuitas `StateSnapshot` lintas-episode.
- **`kino-dag`** — Lowering ke DAG deterministik dengan content-addressed SHA-256 hash per node/shot/target (`render_plan.json`) + *Non-Destructive Edit Ledger*.
- **`kino-publish`** — Verifikasi *strict lockstep* antara `plan_hash` dan manifes artefak hasil GPU *worker* + *Release Ledger*.
- **`kino-cli`** — Antarmuka baris perintah `kino` (`check`, `plan`, `verify-publish`, `emit-state`).
- **`python_bridges/`** — Kerangka modul Python untuk 4 lapisan ekosistem (`ingest_engine`, `director_agent`, `neural_renderer`, `growth_agent`).

## Quick Start

```bash
# Jalankan seluruh unit & integration tests
cargo test

# Cek validitas satu berkas .kino (output JSON untuk AI self-healing loop)
cargo run -p kino-cli -- check examples/amatir_dramatize.kino --format json

# Cek kontinuitas antar-episode (ep_002 mewarisi ep_001_pembuka.kino_state)
cargo run -p kino-cli -- check examples/ep_002_sumpah_bima.kino --format json

# Hasilkan render_plan.json deterministik dengan Merkle/SHA-256 hash
cargo run -p kino-cli -- plan examples/ep_002_sumpah_bima.kino --out target/plan.json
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
│   └── kino-cli/
├── python_bridges/
│   ├── ingest_engine/
│   ├── director_agent/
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
