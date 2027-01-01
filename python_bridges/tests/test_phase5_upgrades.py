"""Phase 5 / v0.3 end-to-end tests: real FFmpeg render backend, Blender script generation,
cloud video API adapters, raw `.mp4` auto-ingest (no SRT), and MCP integration."""

from __future__ import annotations

import json
from pathlib import Path
import shutil
import subprocess
import sys
import pytest

REPO_ROOT = Path(__file__).resolve().parents[2]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from python_bridges.director_agent import DirectorOptions, direct_and_compile  # noqa: E402
from python_bridges.ingest_engine import (  # noqa: E402
    detect_silence_intervals,
    detect_visual_scenes,
    ingest_amateur_video,
    ingest_media_auto,
    probe_media,
)
from python_bridges.mcp_server.tools import KinoToolchain  # noqa: E402
from python_bridges.neural_renderer import (  # noqa: E402
    BlenderHeadlessBackend,
    CloudVideoApiBackend,
    ContentAddressedStore,
    FfmpegCinemaBackend,
    ScaleToZeroScheduler,
    load_render_plan,
)
SAMPLE_KINO_SRC = """
master_targets DualRelease {
    mobile_short: Target(aspect: 9:16, res: 360x640)
}
film "Phase5_RealRender" (format: 9:16, fps: 24fps, color: ACEScg) {
    source Raw = ingest_video("sample.mp4") {
        mode: Amateur_Footage
    }
    sequence Opening [0.0s .. 4.0s] from Raw {
        lighting: Relight(mood: "cool_storm", temp: 4600K),
        audio: [dialogue_clean(-14LUFS)]
        shot Wide [0.0s .. 2.0s]: camera(24mm, f/4.0, rig: Crane_Slow);
        shot Hero [2.0s .. 4.0s]: camera(50mm, f/1.8, rig: Dolly_In);
    }
}
"""


def _require_ffmpeg() -> None:
    if shutil.which("ffmpeg") is None or shutil.which("ffprobe") is None:
        pytest.skip("ffmpeg/ffprobe not installed")


def _kino_bin() -> str:
    for profile in ("release", "debug"):
        cand = REPO_ROOT / "target" / profile / "kino"
        if cand.exists():
            return str(cand)
    subprocess.run(["cargo", "build", "-p", "kino-cli"], cwd=REPO_ROOT, check=True)
    return str(REPO_ROOT / "target" / "debug" / "kino")


def _compile_sample_plan(tmp_path: Path) -> tuple[Path, dict]:
    kino_file = tmp_path / "phase5.kino"
    plan_file = tmp_path / "render_plan.json"
    kino_file.write_text(SAMPLE_KINO_SRC, encoding="utf-8")
    proc = subprocess.run(
        [_kino_bin(), "plan", str(kino_file), "--out", str(plan_file), "--format", "json"],
        capture_output=True,
        text=True,
        check=True,
    )
    assert proc.returncode == 0
    return plan_file, load_render_plan(plan_file)


def _make_synthetic_multiscene_mp4(dest: Path) -> Path:
    """Create a 6s MP4 with 3 sharp color scenes (red, blue, green) and a 1.6s silent dead-air gap."""
    cmd = [
        "ffmpeg",
        "-y",
        "-f",
        "lavfi",
        "-i",
        "color=c=red:s=320x240:r=24:d=2.2",
        "-f",
        "lavfi",
        "-i",
        "color=c=blue:s=320x240:r=24:d=1.6",
        "-f",
        "lavfi",
        "-i",
        "color=c=green:s=320x240:r=24:d=2.2",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:sample_rate=48000:duration=2.2",
        "-f",
        "lavfi",
        "-i",
        "anullsrc=channel_layout=stereo:sample_rate=48000:d=1.6",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=660:sample_rate=48000:duration=2.2",
        "-filter_complex",
        "[0:v][1:v][2:v]concat=n=3:v=1:a=0[v];[3:a][4:a][5:a]concat=n=3:v=0:a=1[a]",
        "-map",
        "[v]",
        "-map",
        "[a]",
        "-c:v",
        "libx264",
        "-preset",
        "veryfast",
        "-pix_fmt",
        "yuv420p",
        "-c:a",
        "aac",
        "-ar",
        "48000",
        "-ac",
        "2",
        str(dest),
    ]
    proc = subprocess.run(cmd, capture_output=True, text=True, check=False)
    assert proc.returncode == 0, f"Synthetic MP4 creation failed:\n{proc.stderr}"
    return dest


def test_ffmpeg_cinema_backend_renders_playable_mp4_with_captions_and_lockstep(tmp_path: Path) -> None:
    _require_ffmpeg()
    plan_path, plan = _compile_sample_plan(tmp_path)

    ass_path = tmp_path / "captions.ass"
    ass_path.write_text(
        """[Script Info]
ScriptType: v4.00+
PlayResX: 360
PlayResY: 640

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
Style: Default,DejaVu Sans,20,&H00FFFFFF,&H0000FFFF,&H00000000,&H64000000,0,0,0,0,100,100,0,0,1,2,1,2,20,20,60,1

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
Dialogue: 0,0:00:00.20,0:00:03.60,Default,,0,0,0,,KINO real FFmpeg master
""",
        encoding="utf-8",
    )

    store = ContentAddressedStore(tmp_path / "cache")
    out_dir = tmp_path / "out_ffmpeg"
    backend = FfmpegCinemaBackend(out_dir=out_dir, captions_ass=ass_path)
    scheduler = ScaleToZeroScheduler(store=store)

    # First run builds playable H.264/AAC MP4
    res1 = scheduler.execute_plan(plan, out_dir=out_dir, backend=backend)
    assert res1.backend == "ffmpeg"
    assert res1.worker_final_state.value == "SCALED_TO_ZERO"
    assert len(res1.usd_scene_files) == 2

    mp4_path = out_dir / "Phase5_RealRender_mobile_short.mp4"
    assert mp4_path.exists() and mp4_path.stat().st_size > 10_000

    probe = probe_media(mp4_path)
    assert probe["video_codec"] == "h264"
    assert probe["audio_codec"] == "aac"
    assert probe["sample_rate"] == 48000
    assert probe["duration_ms"] >= 3500

    # Second run achieves 100% cache hit inside backend_ffmpeg namespace
    res2 = scheduler.execute_plan(plan, out_dir=out_dir, backend=backend)
    assert res2.cache_hit_ratio == 1.0
    assert res2.estimated_gpu_cost_usd == 0.0

    # Rust strict lockstep verify-publish passes on real MP4 manifest
    manifest_path = res1.manifest_paths[0]
    vp = subprocess.run(
        [
            _kino_bin(),
            "verify-publish",
            "--plan",
            str(plan_path),
            "--manifest",
            str(manifest_path),
            "--format",
            "json",
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    assert vp.returncode == 0, f"verify-publish failed:\n{vp.stdout}\n{vp.stderr}"
    assert json.loads(vp.stdout)["status"] == "OK"


def test_blender_headless_backend_dry_run_generates_usd_script(tmp_path: Path) -> None:
    _, plan = _compile_sample_plan(tmp_path)
    store = ContentAddressedStore(tmp_path / "cache")
    out_dir = tmp_path / "out_blender"
    backend = BlenderHeadlessBackend(out_dir=out_dir, dry_run=True)
    res = ScaleToZeroScheduler(store=store).execute_plan(plan, out_dir=out_dir, backend=backend)
    assert res.backend == "blender"

    script_path = out_dir / "render_Phase5_RealRender_mobile_short.py"
    assert script_path.exists()
    script_text = script_path.read_text(encoding="utf-8")
    assert "bpy.ops.wm.usd_import" in script_text
    assert "scene.usda" in script_text
    assert "AgX" in script_text


@pytest.mark.parametrize("provider", ["fal", "veo", "runway"])
def test_cloud_video_api_backend_dry_run_and_mock_transport(tmp_path: Path, provider: str) -> None:
    _require_ffmpeg()
    _, plan = _compile_sample_plan(tmp_path)

    # 1. Dry-run writes redacted request manifest
    dry_store = ContentAddressedStore(tmp_path / f"cache_dry_{provider}")
    dry_out = tmp_path / f"out_dry_{provider}"
    dry_backend = CloudVideoApiBackend(provider=provider, out_dir=dry_out, dry_run=True)
    res_dry = ScaleToZeroScheduler(store=dry_store).execute_plan(plan, out_dir=dry_out, backend=dry_backend)
    assert res_dry.backend == provider
    req_file = dry_out / f"cloud_{provider}_Phase5_RealRender_mobile_short.requests.json"
    reqs = json.loads(req_file.read_text(encoding="utf-8"))
    assert len(reqs) == 2
    assert "24mm lens" in json.dumps(reqs[0]["payload"])

    # 2. Mock HTTP transport returning a real local clip stitches into a final MP4
    clip_src = tmp_path / f"mock_{provider}.mp4"
    subprocess.run(
        [
            "ffmpeg",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=navy:s=360x640:r=24:d=2.0",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-pix_fmt",
            "yuv420p",
            str(clip_src),
        ],
        capture_output=True,
        check=True,
    )

    seen_urls: list[str] = []

    def fake_transport(method: str, url: str, headers: dict, body: dict | None) -> dict:
        assert method == "POST"
        seen_urls.append(url)
        return {"video_url": f"file://{clip_src}"}

    live_store = ContentAddressedStore(tmp_path / f"cache_live_{provider}")
    live_out = tmp_path / f"out_live_{provider}"
    live_backend = CloudVideoApiBackend(
        provider=provider,
        out_dir=live_out,
        dry_run=False,
        http_transport=fake_transport,
    )
    ScaleToZeroScheduler(store=live_store).execute_plan(plan, out_dir=live_out, backend=live_backend)
    assert len(seen_urls) == 2
    final_mp4 = live_out / "Phase5_RealRender_mobile_short.mp4"
    assert probe_media(final_mp4)["video_codec"] == "h264"


def test_auto_media_ingest_detects_scenes_and_trims_dead_air_without_srt(tmp_path: Path) -> None:
    _require_ffmpeg()
    raw_mp4 = _make_synthetic_multiscene_mp4(tmp_path / "raw_multiscene.mp4")

    probe = probe_media(raw_mp4)
    assert probe["has_audio"] is True
    assert 5500 <= probe["duration_ms"] <= 6500

    cuts = detect_visual_scenes(raw_mp4, threshold=0.25)
    assert len(cuts) >= 2, f"Expected >=2 visual cuts, got {cuts}"

    silences = detect_silence_intervals(raw_mp4, noise_db=-35.0, min_silence_s=0.8)
    assert len(silences) >= 1, f"Expected silence gap detection, got {silences}"

    manifest = ingest_media_auto(raw_mp4, scene_threshold=0.25)
    assert manifest.metadata["auto_media_ingest"] is True
    assert manifest.metadata["dead_air_trimmed_ms"] >= 1000
    assert len(manifest.beats) >= 2

    # Calling ingest_amateur_video with NO SRT auto-delegates to ingest_media_auto
    delegated = ingest_amateur_video(raw_mp4)
    assert delegated.metadata["auto_media_ingest"] is True

    # Feed straight into Director Agent -> valid .kino + render_plan.json + previz
    out_dir = tmp_path / "directed_auto"
    directed = direct_and_compile(
        manifest,
        DirectorOptions(project_name="Auto_Clip_Test"),
        out_dir=out_dir,
        kino_bin=_kino_bin(),
    )
    assert directed.plan_path.exists()
    assert directed.previz.html_player_path.exists()
    assert directed.heal_report.ok is True


def test_mcp_kino_build_ffmpeg_and_strict_canon(tmp_path: Path) -> None:
    _require_ffmpeg()
    tc = KinoToolchain(kino_bin=_kino_bin(), workspace_root=REPO_ROOT)

    build_res = tc.call_tool(
        "kino_build",
        {
            "source": SAMPLE_KINO_SRC,
            "backend": "ffmpeg",
            "store_dir": str(tmp_path / "mcp_cache"),
            "out_dir": str(tmp_path / "mcp_out"),
        },
    )
    assert build_res["backend"] == "ffmpeg"
    mp4 = Path(tmp_path / "mcp_out" / "Phase5_RealRender_mobile_short.mp4")
    assert mp4.exists() and probe_media(mp4)["video_codec"] == "h264"

    ok_check = tc.call_tool(
        "kino_check",
        {
            "file_path": str(REPO_ROOT / "examples" / "folklore_rawa_pening.kino"),
            "strict_canon": True,
        },
    )
    assert ok_check["status"] == "OK"

    bad_check = tc.call_tool(
        "kino_check",
        {
            "source": 'film "NoCanon" (fps: 24fps) { canon C from "missing.kino" { lock_entity: [Hero] } sequence S [0s..5s] { shot A [0s..5s]: camera(35mm, f/2.0); } }',
            "strict_canon": True,
        },
    )
    assert bad_check["status"] == "COMPILE_ERROR"
    assert bad_check["diagnostics"][0]["error_code"] == "E_MISSING_CANON_FILE"
