"""End-to-end Phase 3 test suite: Universal Ingest, Director Synthesis, Self-Healing Loop, and Continuity Chains."""

from __future__ import annotations

import json
from pathlib import Path
import subprocess
import sys

import pytest

ROOT = Path(__file__).resolve().parents[2]
KINO_BIN = str(ROOT / "target" / "debug" / "kino")
INPUTS = ROOT / "examples" / "inputs"

if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from python_bridges.ingest_engine import (  # noqa: E402
    IngestMode,
    ingest_amateur_video,
    ingest_editorial_article,
    ingest_literary_text,
    ingest_pattern_only,
    ingest_wayang_marathon,
)
from python_bridges.director_agent import (  # noqa: E402
    DirectorOptions,
    direct_and_compile,
    heal_kino_file,
    run_kino_check,
)


def test_amateur_ingest_and_full_director_pipeline(tmp_path: Path) -> None:
    manifest = ingest_amateur_video(
        "rekaman_hp_malam.mp4",
        transcript_path=INPUTS / "rekaman_amatir_transcript.srt",
        target_duration_s=60,
    )
    assert manifest.mode == IngestMode.AMATEUR_FOOTAGE
    assert len(manifest.beats) == 4
    assert manifest.metadata["dead_air_trimmed_ms"] > 0

    res = direct_and_compile(
        manifest,
        DirectorOptions(project_name="Malam_Banjir_Cinema"),
        tmp_path / "amateur_out",
        kino_bin=KINO_BIN,
    )
    assert res.heal_report.ok
    assert res.kino_path.exists()
    assert res.plan_path.exists()
    assert res.previz.storyboard_svg_path.exists()
    assert res.previz.html_player_path.exists()
    assert len(res.plan_hash) == 64


def test_editorial_fact_lock_pipeline(tmp_path: Path) -> None:
    manifest = ingest_editorial_article(
        INPUTS / "artikel_berita_pelabuhan.md",
        image_paths=["pelabuhan_pagi.jpg", "dokumen_audit.jpg"],
        target_duration_s=60,
    )
    assert manifest.mode == IngestMode.EDITORIAL_FACT_LOCK
    assert manifest.metadata["keep_facts"] is True
    assert manifest.beats[0].anchor_image == "pelabuhan_pagi.jpg"

    res = direct_and_compile(
        manifest,
        DirectorOptions(project_name="Audit_Pelabuhan_60s", dual_release=False, primary_aspect="9:16"),
        tmp_path / "editorial_out",
        kino_bin=KINO_BIN,
    )
    assert res.heal_report.ok
    assert "Editorial_FactLock" in res.kino_path.read_text(encoding="utf-8")
    assert "9:16" in res.previz.targets


def test_folklore_literary_pipeline_with_provenance(tmp_path: Path) -> None:
    manifest = ingest_literary_text(
        INPUTS / "cerita_rakyat_rawa_pening.md",
        provenance="Public_Domain_Folklore",
        target_duration_s=90,
    )
    assert manifest.mode == IngestMode.FOLKLORE_REIMAGINE
    assert "BaruKlinting" in manifest.entities

    res = direct_and_compile(
        manifest,
        DirectorOptions(project_name="Legenda_Rawa_Pening_Pilot", primary_aspect="2.39:1"),
        tmp_path / "folklore_out",
        kino_bin=KINO_BIN,
    )
    assert res.heal_report.ok
    assert "Public_Domain_Folklore" in res.kino_path.read_text(encoding="utf-8")


def test_wayang_hitl_override_and_two_episode_continuity_chain(tmp_path: Path) -> None:
    override_path = tmp_path / "hitl_override.json"
    override_path.write_text(
        json.dumps({"wayang_02": {"speaker": "Karna", "cue": "Arrow_Volley"}}),
        encoding="utf-8",
    )

    manifest_ep1 = ingest_wayang_marathon(
        "pentas_kurusetra_4h.mp4",
        INPUTS / "wayang_kurusetra_transcript.txt",
        override_file=override_path,
    )
    assert "Karna" in manifest_ep1.entities
    assert manifest_ep1.metadata["hitl_overrides_applied"] == 1

    ep_dir = tmp_path / "wayang_series"
    res1 = direct_and_compile(
        manifest_ep1,
        DirectorOptions(
            project_name="Kurusetra_Ep01",
            armor_state="Damaged_Cracked",
            lighting_mood="Night_Storm",
            export_state_path="ep01.kino_state",
        ),
        ep_dir,
        kino_bin=KINO_BIN,
        emit_state=True,
    )
    assert res1.state_path is not None and res1.state_path.exists()

    # Episode 2 intentionally shifts lighting_mood to "Crimson_Dawn" without pre-writing a transition:
    # the autonomous self-healing loop MUST detect E_CONTINUITY_MISMATCH and inject the explicit transition!
    res2 = direct_and_compile(
        manifest_ep1,
        DirectorOptions(
            project_name="Kurusetra_Ep02",
            prev_state_path="ep01.kino_state",
            export_state_path="ep02.kino_state",
            armor_state="Damaged_Cracked",
            lighting_mood="Crimson_Dawn",
        ),
        ep_dir,
        kino_bin=KINO_BIN,
        emit_state=True,
    )
    assert res2.heal_report.ok
    assert res2.heal_report.attempts >= 1
    assert any(r.error_code == "E_CONTINUITY_MISMATCH" for r in res2.heal_report.repairs)
    ep2_src = res2.kino_path.read_text(encoding="utf-8")
    assert 'transition lighting_mood from "Night_Storm" to "Crimson_Dawn"' in ep2_src


def test_pattern_only_strips_identity_and_compiles(tmp_path: Path) -> None:
    manifest = ingest_pattern_only(
        [
            {"duration_ms": 3000, "tension": 0.9, "camera_grammar": "Dolly_In"},
            {"duration_ms": 5000, "tension": 0.7, "camera_grammar": "Crane_Slow"},
            {"duration_ms": 4000, "tension": 0.95, "camera_grammar": "Shoulder_Sway"},
        ],
        original_title="Original_Fast_Hook",
    )
    assert manifest.metadata["identity_stripped"] is True
    assert all(b.speaker is None for b in manifest.beats)

    res = direct_and_compile(
        manifest,
        DirectorOptions(project_name="Original_Fast_Hook"),
        tmp_path / "pattern_out",
        kino_bin=KINO_BIN,
    )
    assert res.heal_report.ok


def test_self_healing_repairs_broken_units_timelines_and_fidelity(tmp_path: Path) -> None:
    broken = tmp_path / "broken_ai_draft.kino"
    broken.write_text(
        """film "BrokenDraft" (format: 9:16, fps: 24, color: ACEScg) {
    source Brief = ingest_editorial(article: "news.md") {
        mode: Editorial_FactLock,
        keep_facts: false
    }
    sequence Opening [12.0s .. 4.0s] {
        camera: VirtualRig(lens: 35),
        lighting: Relight(mood: "studio", temp: 5600),
        voiceover: narrate("Headline", loudness: -14)
    }
}
""",
        encoding="utf-8",
    )

    before = run_kino_check(broken, kino_bin=KINO_BIN)
    assert not before.ok
    assert before.error_count >= 3

    report = heal_kino_file(broken, kino_bin=KINO_BIN, max_attempts=6)
    assert report.ok, f"Expected full auto-heal, remaining: {report.remaining_diagnostics}"
    assert report.attempts >= 2  # Round 1 heals outer fps/fidelity/range; round 2 heals inner lens/temp/loudness
    repaired_codes = {r.error_code for r in report.repairs}
    assert "E_INVALID_PHYSICAL_UNIT" in repaired_codes
    assert "E_INVALID_TIMELINE_RANGE" in repaired_codes
    assert "E_FIDELITY_VIOLATION" in repaired_codes

    healed_src = broken.read_text(encoding="utf-8")
    assert "24fps" in healed_src
    assert "35mm" in healed_src
    assert "5600K" in healed_src
    assert "-14LUFS" in healed_src
    assert "keep_facts: true" in healed_src

    after = run_kino_check(broken, kino_bin=KINO_BIN)
    assert after.ok and after.error_count == 0


def test_director_agent_cli_folklore_and_heal(tmp_path: Path) -> None:
    out_dir = tmp_path / "cli_folklore"
    proc = subprocess.run(
        [
            sys.executable,
            "-m",
            "python_bridges.director_agent",
            "--kino-bin",
            KINO_BIN,
            "folklore",
            "--text",
            str(INPUTS / "cerita_rakyat_rawa_pening.md"),
            "--name",
            "CLI_Rawa_Pening",
            "--out-dir",
            str(out_dir),
        ],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=True,
    )
    payload = json.loads(proc.stdout)
    assert payload["status"] == "OK"
    assert Path(payload["kino_path"]).exists()
    assert Path(payload["plan_path"]).exists()
    assert Path(payload["previz_player"]).exists()
