# KINO: Bahasa Pemrograman Sinematik Deterministik, Compiler Otonom & Ekosistem Dramatisasi Video

- **Versi Spesifikasi:** `2.0-unified`
- **Tanggal:** 31 Desember 2026
- **Target Sistem:** Linux / Windows (`x86_64` & `ARM64`) + GPU Compute (*Remote Worker* / *Cloud Scale-to-Zero*)
- **Paradigma:** Deklaratif-Hibrida, *Statically-Typed Physical Units*, *Immutable Scene IR*, *AI-Native Self-Healing*, *Universal Dramatic Compiler*

---

## 1. Abstrak Eksekutif

**KINO** adalah bahasa pemrograman sinematik deterministik sekaligus **Universal Dramatic Compiler** untuk mengubah sumber mentah apa pun menjadi produksi sinematik yang tervalidasi — mulai dari rekaman amatir kejadian sehari-hari, artikel berita + gambar pendukung, novel/cerita rakyat (*folklore*), hingga pertunjukan marathon 3–4 jam seperti wayang kulit yang dipecah menjadi seri klip 1–2 menit.

**Rust** berperan sebagai bahasa implementasi *compiler* inti (`crates/`), sementara berkas **`.kino`** menjadi *single source of truth* yang dapat ditulis, diverifikasi, dan diperbaiki secara otomatis oleh agen AI melalui diagnostik JSON terstruktur. Pemrosesan berat (*neural rendering*, *3DGS*, *diarization*, *batch GPU*) dipisahkan ke lapisan *worker* (`python_bridges/`) menggunakan kontrak `render_plan.json` yang terikat oleh hash kriptografis.

---

## 2. Prinsip Desain Utama

1. **Sintaks Kanonik Tunggal:** Satu bentuk baku untuk deklarasi kamera, cahaya, *blocking*, *dramaturgy*, dan *timeline* agar hemat token LLM dan meminimalkan halusinasi.
2. **Sistem Tipe Satuan Fisik Wajib:** Nilai tanpa satuan yang sesuai atau operasi lintas domain ditolak saat kompilasi (`35mm`, `f/1.8`, `24fps`, `4800K`, `+1.5EV`, `-14LUFS`, `-1.0dBTP`, `1.8m`, `188cm`, `180deg`, `4.5m/s`, `48kHz`).
3. **Kontrak Fidelitas & Audit (`fidelity` + *Edit Ledger*):** Membedakan mode faktual/dokumenter (`Strict_Doc`, `Editorial_FactLock`) dari dramatisasi kreatif (`Stylized_Cinema`, `Cinema_Reinvent`, `Folklore_Reimagine`), serta mencatat jejak sumber dan *timecode* asli untuk *rollback* dan audit hak cipta.
4. **Kontinuitas Lintas Episode (`canon` + `StateSnapshot`):** Mengunci identitas aset, *voiceprint*, properti, luka/kerusakan kostum, dan cuaca antar-episode agar tidak terjadi *identity drift*.
5. **Diagnostik JSON untuk *Self-Healing Loop*:** Setiap kegagalan kompilasi memancarkan JSON deterministik (`E_CONTINUITY_MISMATCH`, `E_INVALID_TIMELINE_RANGE`, `E_TIMELINE_OVERLAP`, `E_TIMELINE_GAP`, `E_INVALID_PHYSICAL_UNIT`, dll.) dengan `span` akurat dan `auto_fix_hint`.
6. **Strict Lockstep pada Distribusi (`kino-publish`):** Artefak render dari GPU *worker* ditolak jika `plan_hash` tidak cocok dengan manifes kompilasi.

---

## 3. Pipeline Sinkronisasi Compiler (`crates/`)

```text
[.kino files + .kino_state]
          │
          ▼
  kino-lexer-parser  ──▶ Flat Arena Scene AST (dengan Span akurat)
          │
          ▼
  kino-typecheck     ──▶ Validasi satuan fisik (mm, ms, s, fps, K, EV, LUFS, f/...)
          │              + Timeline window (range, overlap, gap, bounds)
          │              + Continuity & StateSnapshot antar-episode
          │              + Kontrak fidelity
          ▼
  kino-dag           ──▶ Deterministic DAG IR + SHA-256 Content-Addressed Hash
         / \             per shot / audio / shader / render target + Edit Ledger
        /   \
       ▼     ▼
[JSON Diag] [render_plan.json] ──▶ Self-healing AI loop / GPU Worker / kino-publish
```

---

## 4. Tipe Data Fisik & Kontrol Domain

| Domain | Tipe | Contoh Literal | Aturan Validasi |
| :--- | :--- | :--- | :--- |
| **Waktu & Ritme** | `Duration`, `Timecode`, `Rate` | `90s`, `450ms`, `02h14m10s`, `24fps` | Menolak `end <= start`, *overlap*, *gap* tak disengaja, `fps <= 0` |
| **Optik** | `LengthMm` (`Focal`), `ApertureF`, `AngleDeg` | `35mm`, `85mm`, `f/1.8`, `180deg` | `lens > 0mm`, `aperture > 0`, sudut valid |
| **Ruang & Gerak** | `LengthM`, `LengthCm`, `SpeedMps` | `1.8m`, `188cm`, `4.5m/s` | Cek dimensi & batas wajar |
| **Cahaya & Warna** | `Kelvin`, `ExposureEv`, `ColorSpace` | `3200K`, `4800K`, `+1.5EV`, `ACEScg` | `1000K..=20000K`, konsistensi *color space* |
| **Audio** | `LoudnessLufs`, `TruePeakDbtp`, `FrequencyKhz` | `-14LUFS`, `-1.0dBTP`, `48kHz` | `LUFS <= 0`, `dBTP <= 0`, `kHz > 0` |
| **Rasio & Resolusi** | `AspectRatio`, `Resolution` | `16:9`, `2.39:1`, `9:16`, `4096x1716` | Resolusi positif, rasio terverifikasi |

---

## 5. Kontrak Diagnostik JSON (`kino-diagnostic`)

```json
{
  "status": "COMPILE_ERROR",
  "error_code": "E_CONTINUITY_MISMATCH",
  "file": "examples/ep_002_sumpah_bima.kino",
  "span": { "file": "examples/ep_002_sumpah_bima.kino", "line": 22, "col": 5 },
  "entity": "Clip_002.armor_state",
  "expected_from_prev_state": "Damaged_Cracked",
  "found_in_current": "Pristine",
  "auto_fix_hint": "Inherit armor_state from PrevState or add explicit transition statement."
}
```

---

## 6. Kontrak `render_plan.json` (`kino-dag`) & Lockstep (`kino-publish`)

`render_plan.json` bersifat deterministik (menggunakan struktur terurut dan SHA-256). Setiap perubahan lokal pada satu *shot* (misalnya temperatur warna) hanya mengubah hash node `shader_pass` dan `composite` terkait, tanpa mengganti hash `ingest` atau *shot* lainnya.

Modul `kino-publish` memverifikasi kecocokan `plan_hash`, target rasio, dan bahasa lokalisasi sebelum mengizinkan artefak masuk ke `release_ledger.json`.

---

## 7. Ekosistem 7 Lapisan & Peta Jalan

1. **Fase 1 (Selesai):** Core Compiler Rust (`kino-lexer-parser`, `kino-typecheck`, `kino-diagnostic`, `kino-dag`, `kino-publish`, `kino-cli`), contoh `.kino` lintas domain, dan kontrak awal `python_bridges/`.
2. **Fase 2 (Selesai):** Canonical formatter (`kino-fmt`), DAG Cache Diff (`kino diff`), dan headless local previz (`kino-previz`: `previz_manifest.json`, `storyboard.svg`, `previz_player.html`) untuk validasi *cut* & *framing* `9:16` / `2.39:1`.
3. **Fase 3 (Selesai):** Universal Ingest (`ingest_engine`: wayang + HITL override, amatir + SRT, editorial fact-lock, literatur/folklor, *pattern-only*) + *Director Agent* (`synthesizer.py` + `DiagnosticAutoHealer` *self-healing loop*).
4. **Fase 4 (Selesai):** Remote GPU *scale-to-zero* scheduler + `ContentAddressedStore`, backend hibrida OpenUSD (`.usda`) / neural shader / lip-sync / ACEScg, glosarium lokalisasi + caption *safe-zone* `.ass`/`.srt`, *strict lockstep* `release_queue.json`, dan *retention telemetry feedback loop*.
