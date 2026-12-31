# KINO Python Bridges (`python_bridges/`)

Lapisan orkestrasi Python yang terhubung ke compiler inti Rust (`kino-cli`) melalui kontrak deterministik (`DiagnosticReport` JSON & `render_plan.json`).

## Modul

1. **`ingest_engine/`** — Ekstraksi universal: *wayang kulit* (diarization, *kepyak/cempala*, 2D→3D pose), rekaman amatir (*motion beats*, *scene triage*), berita editorial (artikel + gambar jangkar), dan literatur/cerita rakyat (*beat graph*).
2. **`director_agent/`** — Sintesis naskah dramatis (*dramaturgy*), pemotongan klip 1–2 menit, dan **Self-Healing Loop** yang mengeksekusi `kino check --format json` hingga seluruh diagnostik bersih.
3. **`neural_renderer/`** — Konsumen `render_plan.json` untuk *headless* 3D *previz* maupun *remote GPU worker* (OpenUSD / 3DGS / *relighting* / *lip-sync*) yang mengembalikan `WorkerArtifactManifest` dengan `plan_hash` terkunci.
4. **`growth_agent/`** — Glosarium lokalisasi ID→EN, generator `release_queue.json`, dan antarmuka *telemetry* retensi.
