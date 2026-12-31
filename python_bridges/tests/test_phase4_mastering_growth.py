"""End-to-end Phase 4 test suite: Content-Addressed Artifact Store, Scale-to-Zero GPU Worker,
OpenUSD/ACEScg Hybrid Backend, Cultural Localization, Safe-Zone Captions, Lockstep Publish, and Telemetry Loop."""

from __future__ import annotations

import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
KINO_BIN = str(ROOT / "target" / "debug" / "kino")
INPUTS = ROOT / "examples" / "inputs"

if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from python_bridges.ingest_engine import ingest_literary_text  # noqa: E402
from python_bridges.director_agent import DirectorOptions, direct_and_compile  # noqa: E402
from python_bridges.neural_renderer import (  # noqa: E402
    ContentAddressedStore,
    ScaleToZeroScheduler,
    WorkerState,
    load_render_plan,
)
from python_bridges.growth_agent import (  # noqa: E402
    RetentionTelemetry,
    analyze_retention_telemetry,
    annotate_with_glossary,
    check_audio_mastering_compliance,
    generate_safe_zone_ass_captions,
    generate_srt_captions,
    verify_and_enqueue_release,
)


def test_full_phase1_to_phase4_incremental_gpu_and_growth_pipeline(tmp_path: Path) -> None:
    # 1. Phase 1-3: Ingest folklore -> Director synthesize -> self-heal -> plan -> previz
    manifest = ingest_literary_text(
        INPUTS / "cerita_rakyat_rawa_pening.md",
        provenance="Public_Domain_Folklore",
        target_duration_s=80,
    )
    build_dir = tmp_path / "rawa_pening"
    directed = direct_and_compile(
        manifest,
        DirectorOptions(project_name="Rawa_Pening_Ep01", dual_release=True),
        build_dir,
        kino_bin=KINO_BIN,
    )
    plan_v1 = load_render_plan(directed.plan_path)

    # 2. Phase 4 Cold Build on Scale-to-Zero GPU Worker
    store = ContentAddressedStore(tmp_path / "artifact_store")
    scheduler = ScaleToZeroScheduler(store=store, gpu_sku="L40S")
    render_out = tmp_path / "render_v1"
    cold = scheduler.execute_plan(plan_v1, out_dir=render_out)

    assert cold.worker_final_state == WorkerState.SCALED_TO_ZERO
    assert cold.lifecycle_events[0] == "SCALED_TO_ZERO"
    assert any(ev.startswith("PROVISIONING:L40S") for ev in cold.lifecycle_events)
    assert cold.lifecycle_events[-1] == "SCALED_TO_ZERO"
    assert len(cold.cached_nodes) == 0
    assert len(cold.executed_nodes) == len(plan_v1["nodes"])
    assert len(cold.usd_scene_files) >= 1
    assert "#usda 1.0" in Path(cold.usd_scene_files[0]).read_text(encoding="utf-8")
    assert len(cold.manifest_paths) == 2  # cinema_wide + mobile_short

    # 3. 100% Warm Re-Run -> zero GPU provisioning!
    warm_same = scheduler.execute_plan(plan_v1, out_dir=tmp_path / "render_same")
    assert warm_same.cache_hit_ratio == 1.0
    assert warm_same.estimated_gpu_seconds == 0.0
    assert warm_same.estimated_gpu_cost_usd == 0.0
    assert not any(ev.startswith("PROVISIONING") for ev in warm_same.lifecycle_events)

    # 4. Lighting-only edit -> warm incremental build reuses ingest, camera, and audio passes!
    edited_kino = build_dir / "Rawa_Pening_Ep01_relight.kino"
    orig_src = directed.kino_path.read_text(encoding="utf-8")
    edited_src = orig_src.replace("4800K", "3400K").replace("5000K", "3400K")
    assert edited_src != orig_src
    edited_kino.write_text(edited_src, encoding="utf-8")

    plan_v2_path = build_dir / "render_plan_v2.json"
    subprocess.run(
        [KINO_BIN, "plan", str(edited_kino), "--out", str(plan_v2_path)],
        check=True,
        capture_output=True,
    )
    plan_v2 = load_render_plan(plan_v2_path)
    warm_relight = scheduler.execute_plan(plan_v2, out_dir=tmp_path / "render_v2")

    assert warm_relight.worker_final_state == WorkerState.SCALED_TO_ZERO
    assert warm_relight.cache_hit_ratio > 0.4
    assert warm_relight.saved_gpu_seconds > 0.0
    assert any(nid.startswith("ingest:") for nid in warm_relight.cached_nodes)
    assert any(nid.endswith(":audio") for nid in warm_relight.cached_nodes)
    assert any(nid.endswith(":camera") for nid in warm_relight.cached_nodes)
    assert any(nid.endswith(":shader") for nid in warm_relight.executed_nodes)

    # 5. Layer 6: Cultural Glossary + Safe-Zone 9:16 ASS/SRT Captions + Audio Compliance
    annotated, matched = annotate_with_glossary(
        "Baru Klinting memasuki Desa Pathok menjelang lahirnya Rawa Pening."
    )
    assert "Baru Klinting" in matched and "Rawa Pening" in matched
    assert "Lake of Clear Waters" in annotated

    previz_manifest = json.loads(directed.previz.manifest_path.read_text(encoding="utf-8"))
    mobile_target = next(t for t in previz_manifest["targets"] if t["aspect_raw"] == "9:16")
    beats_dicts = [{"start_ms": b.start_ms, "end_ms": b.end_ms, "summary": b.summary} for b in manifest.beats]
    ass_text = generate_safe_zone_ass_captions(
        beats_dicts,
        width=mobile_target["width"],
        height=mobile_target["height"],
        safe_zone=mobile_target["safe_zone"],
    )
    srt_text = generate_srt_captions(beats_dicts)
    assert "PlayResX: 1080" in ass_text and "PlayResY: 1920" in ass_text
    assert "Dialogue: 0," in ass_text
    assert "-->" in srt_text

    ass_path = tmp_path / "captions_9x16.ass"
    srt_path = tmp_path / "captions.srt"
    ass_path.write_text(ass_text, encoding="utf-8")
    srt_path.write_text(srt_text, encoding="utf-8")

    audio_ok = check_audio_mastering_compliance(-14.0, -1.0)
    audio_bad = check_audio_mastering_compliance(-8.0, -0.2)
    assert audio_ok.passed
    assert not audio_bad.passed and len(audio_bad.issues) == 2

    # 6. Layer 7: Rust Lockstep `verify-publish` + Idempotent `release_queue.json`
    ledger_path = tmp_path / "release_ledger.json"
    queue_path = tmp_path / "release_queue.json"
    mobile_manifest_path = next(p for p in warm_relight.manifest_paths if "mobile_short" in p)

    queued = verify_and_enqueue_release(
        plan_path=plan_v2_path,
        manifest_path=mobile_manifest_path,
        ledger_path=ledger_path,
        queue_path=queue_path,
        title_en="Legend of Rawa Pening — Ep 01 (Cinematic Short)",
        tags=["folklore", "indonesia", "cinema", "kino"],
        captions_ass_path=str(ass_path),
        captions_srt_path=str(srt_path),
        kino_bin=KINO_BIN,
    )
    assert queued.plan_hash == plan_v2["plan_hash"]
    assert ledger_path.exists()
    queue_data = json.loads(queue_path.read_text(encoding="utf-8"))
    assert len(queue_data) == 1

    # Verify stale v1 manifest is strictly rejected against v2 plan!
    stale_v1_manifest = next(p for p in cold.manifest_paths if "mobile_short" in p)
    try:
        verify_and_enqueue_release(
            plan_path=plan_v2_path,
            manifest_path=stale_v1_manifest,
            ledger_path=ledger_path,
            queue_path=queue_path,
            title_en="Should Fail",
            kino_bin=KINO_BIN,
        )
        raise AssertionError("Stale v1 manifest must be rejected against v2 RenderPlan")
    except RuntimeError as exc:
        assert "E_LOCKSTEP_HASH_MISMATCH" in str(exc)

    # 7. Layer 7: Retention Telemetry Feedback Loop -> Director tuning hints
    feedback = analyze_retention_telemetry(
        RetentionTelemetry(
            episode_id="Rawa_Pening_Ep01",
            platform="youtube_shorts",
            views=125_000,
            hook_3s_hold_rate=0.58,
            avg_view_percentage=0.44,
            sharpest_dropoff_ms=14_500,
        )
    )
    assert feedback.tighten_hook_to_ms == 2200
    assert feedback.cut_pace_multiplier > 1.0
    assert feedback.boost_climax_tension is True
    assert len(feedback.recommendations) == 3


def test_neural_renderer_cli_build_command(tmp_path: Path) -> None:
    plan_path = tmp_path / "ep02_plan.json"
    subprocess.run(
        [
            KINO_BIN,
            "plan",
            str(ROOT / "examples" / "ep_002_sumpah_bima.kino"),
            "--out",
            str(plan_path),
        ],
        check=True,
        capture_output=True,
    )
    proc = subprocess.run(
        [
            sys.executable,
            "-m",
            "python_bridges.neural_renderer",
            "build",
            "--plan",
            str(plan_path),
            "--store",
            str(tmp_path / "cache"),
            "--out-dir",
            str(tmp_path / "out"),
            "--gpu-sku",
            "RTX_4090",
        ],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=True,
    )
    payload = json.loads(proc.stdout)
    assert payload["worker_final_state"] == "SCALED_TO_ZERO"
    assert len(payload["target_manifests"]) == 2
