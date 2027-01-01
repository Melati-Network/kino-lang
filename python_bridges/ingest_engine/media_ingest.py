"""Automatic raw media ingest using ffprobe + FFmpeg scene detection + silencedetect.

Turns a raw `.mp4` / `.mov` / `.mkv` clip directly into a KINO `IngestManifest`
with dead-air trimmed and visual scene cuts detected — NO `.srt` file required.
Optionally invokes a local `whisper` CLI if installed and `use_whisper=True`.
"""

from __future__ import annotations

import json
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
from typing import Any

from . import IngestManifest, IngestMode, SceneBeat


def _parse_fps(rate_str: str | None) -> float:
    if not rate_str:
        return 24.0
    if "/" in rate_str:
        num_s, den_s = rate_str.split("/", 1)
        try:
            den = float(den_s)
            return round(float(num_s) / den, 3) if den > 0 else 24.0
        except ValueError:
            return 24.0
    try:
        return round(float(rate_str), 3)
    except ValueError:
        return 24.0


def probe_media(media_path: str | Path) -> dict[str, Any]:
    """Probe container duration, video resolution/fps/codec, and audio presence via `ffprobe`."""
    p = Path(media_path)
    if not p.exists():
        raise FileNotFoundError(f"Media file not found: {p}")
    if shutil.which("ffprobe") is None:
        raise RuntimeError("ffprobe binary not found on PATH. Install ffmpeg to probe raw media.")

    proc = subprocess.run(
        [
            "ffprobe",
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
            str(p),
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    if proc.returncode != 0:
        raise RuntimeError(f"ffprobe failed on '{p}': {proc.stderr.strip()}")

    raw = json.loads(proc.stdout or "{}")
    fmt = raw.get("format", {})
    streams = raw.get("streams", [])
    video = next((s for s in streams if s.get("codec_type") == "video"), None)
    audio = next((s for s in streams if s.get("codec_type") == "audio"), None)

    duration_s = float(fmt.get("duration") or (video or {}).get("duration") or 0.0)
    return {
        "path": str(p),
        "duration_ms": int(round(duration_s * 1000.0)),
        "width": int(video.get("width", 0)) if video else 0,
        "height": int(video.get("height", 0)) if video else 0,
        "fps": _parse_fps((video or {}).get("avg_frame_rate") or (video or {}).get("r_frame_rate")),
        "video_codec": (video or {}).get("codec_name"),
        "has_audio": audio is not None,
        "audio_codec": (audio or {}).get("codec_name"),
        "sample_rate": int(audio.get("sample_rate", 0)) if audio and audio.get("sample_rate") else None,
    }


def detect_visual_scenes(media_path: str | Path, threshold: float = 0.28) -> list[int]:
    """Detect visual scene change timestamps (in ms) using FFmpeg `select='gt(scene,...)'`."""
    p = Path(media_path)
    if not p.exists():
        raise FileNotFoundError(f"Media file not found: {p}")
    if shutil.which("ffmpeg") is None:
        return []

    proc = subprocess.run(
        [
            "ffmpeg",
            "-hide_banner",
            "-i",
            str(p),
            "-vf",
            f"select='gt(scene,{threshold:.3f})',showinfo",
            "-f",
            "null",
            "-",
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    cuts_ms: list[int] = []
    for m in re.finditer(r"pts_time:([0-9]+(?:\.[0-9]+)?)", proc.stderr):
        ts_ms = int(round(float(m.group(1)) * 1000.0))
        if ts_ms > 200 and (not cuts_ms or ts_ms - cuts_ms[-1] >= 400):
            cuts_ms.append(ts_ms)
    return sorted(set(cuts_ms))


def detect_silence_intervals(
    media_path: str | Path,
    noise_db: float = -35.0,
    min_silence_s: float = 0.8,
) -> list[tuple[int, int]]:
    """Detect silent dead-air intervals `[(start_ms, end_ms), ...]` using FFmpeg `silencedetect`."""
    p = Path(media_path)
    if not p.exists():
        raise FileNotFoundError(f"Media file not found: {p}")
    if shutil.which("ffmpeg") is None:
        return []

    proc = subprocess.run(
        [
            "ffmpeg",
            "-hide_banner",
            "-i",
            str(p),
            "-af",
            f"silencedetect=noise={noise_db:.1f}dB:d={min_silence_s:.2f}",
            "-f",
            "null",
            "-",
        ],
        capture_output=True,
        text=True,
        check=False,
    )

    intervals: list[tuple[int, int]] = []
    pending_start_ms: int | None = None
    for line in proc.stderr.splitlines():
        ms = re.search(r"silence_start:\s*([0-9]+(?:\.[0-9]+)?)", line)
        if ms:
            pending_start_ms = int(round(float(ms.group(1)) * 1000.0))
            continue
        me = re.search(r"silence_end:\s*([0-9]+(?:\.[0-9]+)?)", line)
        if me and pending_start_ms is not None:
            end_ms = int(round(float(me.group(1)) * 1000.0))
            if end_ms > pending_start_ms:
                intervals.append((pending_start_ms, end_ms))
            pending_start_ms = None
    return intervals


def _subtract_silences(
    total_ms: int,
    silences: list[tuple[int, int]],
) -> tuple[list[tuple[int, int]], int]:
    if total_ms <= 0:
        return [], 0
    if not silences:
        return [(0, total_ms)], 0

    merged: list[tuple[int, int]] = []
    for s, e in sorted(silences):
        s_clamped = max(0, min(total_ms, s))
        e_clamped = max(s_clamped, min(total_ms, e))
        if e_clamped <= s_clamped:
            continue
        if merged and s_clamped <= merged[-1][1]:
            merged[-1] = (merged[-1][0], max(merged[-1][1], e_clamped))
        else:
            merged.append((s_clamped, e_clamped))

    active: list[tuple[int, int]] = []
    cursor = 0
    trimmed_ms = 0
    for s, e in merged:
        if s > cursor:
            active.append((cursor, s))
        trimmed_ms += e - s
        cursor = e
    if cursor < total_ms:
        active.append((cursor, total_ms))

    if not active:
        return [(0, total_ms)], 0
    return active, trimmed_ms


def _split_by_scene_cuts(
    active_ranges: list[tuple[int, int]],
    scene_cuts_ms: list[int],
    min_segment_ms: int = 1000,
) -> list[tuple[int, int]]:
    segments: list[tuple[int, int]] = []
    for start, end in active_ranges:
        interior_cuts = [c for c in scene_cuts_ms if start + min_segment_ms <= c <= end - min_segment_ms]
        points = [start, *interior_cuts, end]
        for a, b in zip(points, points[1:]):
            if b - a >= min_segment_ms:
                segments.append((a, b))
            elif segments and a == segments[-1][1]:
                segments[-1] = (segments[-1][0], b)
            elif b > a:
                segments.append((a, b))
    return segments


def transcribe_with_whisper_cli(
    media_path: str | Path,
    model: str = "base",
) -> list[tuple[int, int, str]] | None:
    """Optionally transcribe audio via local `whisper` CLI; returns `None` if unavailable."""
    whisper_bin = shutil.which("whisper")
    if whisper_bin is None:
        return None
    p = Path(media_path)
    if not p.exists():
        return None

    from .extractors import _parse_srt  # local import avoids circular dependency

    with tempfile.TemporaryDirectory(prefix="kino_whisper_") as td:
        proc = subprocess.run(
            [
                whisper_bin,
                str(p),
                "--model",
                model,
                "--output_format",
                "srt",
                "--output_dir",
                td,
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        if proc.returncode != 0:
            return None
        srt_files = list(Path(td).glob("*.srt"))
        if not srt_files:
            return None
        return _parse_srt(srt_files[0].read_text(encoding="utf-8"))


def ingest_media_auto(
    media_path: str | Path,
    *,
    target_duration_s: int = 60,
    source_id: str = "Raw",
    scene_threshold: float = 0.28,
    silence_noise_db: float = -35.0,
    min_silence_s: float = 0.8,
    use_whisper: bool = False,
) -> IngestManifest:
    """Automatically analyze raw `.mp4` / media into a trimmed, beat-segmented `IngestManifest`."""
    probe = probe_media(media_path)
    total_ms = int(probe["duration_ms"]) or (target_duration_s * 1000)

    scene_cuts = detect_visual_scenes(media_path, threshold=scene_threshold)
    silences = (
        detect_silence_intervals(
            media_path,
            noise_db=silence_noise_db,
            min_silence_s=min_silence_s,
        )
        if probe["has_audio"]
        else []
    )
    active_ranges, dead_air_trimmed_ms = _subtract_silences(total_ms, silences)
    segments = _split_by_scene_cuts(active_ranges, scene_cuts)
    if not segments:
        segments = [(0, max(3000, total_ms))]

    whisper_entries = transcribe_with_whisper_cli(media_path) if use_whisper else None

    beats: list[SceneBeat] = []
    cursor_ms = 0
    for idx, (src_start, src_end) in enumerate(segments):
        dur_ms = max(3000, src_end - src_start)
        summary = f"Detected visual scene {idx + 1} ({src_start}ms..{src_end}ms)"
        if whisper_entries:
            overlapping = [
                txt for ws, we, txt in whisper_entries if we > src_start and ws < src_end
            ]
            if overlapping:
                summary = " ".join(overlapping)

        # Higher tension on opening hook, scene cuts, and final beat
        if idx == 0:
            emotion, tension = "urgent", 0.86
        elif idx == len(segments) - 1:
            emotion, tension = "climax", 0.90
        elif src_start in scene_cuts or any(abs(src_start - c) <= 500 for c in scene_cuts):
            emotion, tension = "action", 0.78
        else:
            emotion, tension = "tense", 0.65

        beats.append(
            SceneBeat(
                beat_id=f"auto_{idx:02d}",
                start_ms=cursor_ms,
                end_ms=cursor_ms + dur_ms,
                summary=summary,
                emotion=emotion,
                tension=tension,
                source_start_ms=src_start,
                source_end_ms=src_end,
            )
        )
        cursor_ms += dur_ms

    peak_beat = max(beats, key=lambda b: b.tension)
    return IngestManifest(
        source_id=source_id,
        mode=IngestMode.AMATEUR_FOOTAGE,
        uri=str(media_path),
        provenance="original_footage_auto_ingest",
        target_duration_ms=max(cursor_ms, 5000),
        entities=["Primary_Subject"],
        beats=beats,
        metadata={
            "auto_media_ingest": True,
            "media_probe": probe,
            "probed_duration_ms": probe["duration_ms"],
            "visual_scene_cuts_ms": scene_cuts,
            "silence_intervals_ms": [[s, e] for s, e in silences],
            "dead_air_trimmed_ms": dead_air_trimmed_ms,
            "whisper_used": bool(whisper_entries),
            "hook_range": "0.0s..3.0s",
            "climax_beat_id": peak_beat.beat_id,
            "extract": ["visual_scene_cuts", "silencedetect_dead_air", "media_probe"],
        },
    )
