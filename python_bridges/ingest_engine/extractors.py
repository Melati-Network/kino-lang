"""Universal domain extractors for KINO Phase 3.

Supports:
1. Amateur video + SRT transcript scene triage (dead-air trimming, tension scoring, hook selection)
2. Wayang kulit marathon slicing (dalang cues, pathet, character locking, human-in-the-loop overrides)
3. Editorial news article + supporting anchor images (Editorial_FactLock)
4. Literary / Indonesian folklore markdown parsing with copyright provenance tracking
5. Pattern-Only viral pacing extraction (strips identity/dialogue, retains only rhythm & camera grammar)
"""

from __future__ import annotations

import json
from pathlib import Path
import re
import shutil
import subprocess
from typing import Any

from . import IngestManifest, IngestMode, SceneBeat


_TENSION_KEYWORDS: dict[str, tuple[str, float]] = {
    "blackout": ("tense", 0.78),
    "storm": ("tense", 0.76),
    "siren": ("urgent", 0.85),
    "warning": ("climax", 0.95),
    "evacuate": ("climax", 0.94),
    "clash": ("climax", 0.96),
    "battle": ("climax", 0.92),
    "explosion": ("climax", 0.97),
    "chase": ("action", 0.89),
    "sabetan": ("action", 0.90),
    "kepyak": ("action", 0.78),
    "vow": ("dramatic", 0.86),
    "erupt": ("climax", 0.95),
    "flood": ("climax", 0.93),
    "rescue": ("relief", 0.48),
    "safe": ("relief", 0.45),
    "audit": ("analytical", 0.60),
    "efficiency": ("analytical", 0.55),
    "turnaround": ("analytical", 0.55),
    "mist": ("mysterious", 0.55),
}


def _score_emotion_tension(text: str, cue: str | None = None) -> tuple[str, float]:
    combined = f"{text} {cue or ''}".lower()
    best_emotion = "neutral"
    best_tension = 0.45
    for kw, (emo, score) in _TENSION_KEYWORDS.items():
        if kw in combined and score > best_tension:
            best_emotion = emo
            best_tension = score
    if "!" in text:
        best_tension = min(1.0, round(best_tension + 0.08, 2))
    return best_emotion, round(best_tension, 2)


def _srt_ts_to_ms(ts: str) -> int:
    # Format: HH:MM:SS,mmm or HH:MM:SS.mmm
    clean = ts.strip().replace(",", ".")
    h, m, s = clean.split(":")
    return int(round((int(h) * 3600 + int(m) * 60 + float(s)) * 1000))


def _hms_to_ms(ts: str) -> int:
    parts = [int(p) for p in ts.strip().split(":")]
    if len(parts) == 3:
        h, m, s = parts
    elif len(parts) == 2:
        h, m, s = 0, parts[0], parts[1]
    else:
        h, m, s = 0, 0, parts[0]
    return (h * 3600 + m * 60 + s) * 1000


def ms_to_kino_timecode(ms: int) -> str:
    total_s = max(0, ms // 1000)
    h = total_s // 3600
    m = (total_s % 3600) // 60
    s = total_s % 60
    return f"{h:02d}h{m:02d}m{s:02d}s"


def _probe_video_duration_ms(video_path: str | Path) -> int | None:
    p = Path(video_path)
    if not p.exists() or shutil.which("ffprobe") is None:
        return None
    proc = subprocess.run(
        [
            "ffprobe",
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
            str(p),
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    if proc.returncode != 0:
        return None
    try:
        return int(round(float(proc.stdout.strip()) * 1000))
    except ValueError:
        return None


def _parse_srt(srt_text: str) -> list[tuple[int, int, str]]:
    blocks = re.split(r"\r?\n\r?\n", srt_text.strip())
    entries: list[tuple[int, int, str]] = []
    for block in blocks:
        lines = [ln.strip() for ln in block.splitlines() if ln.strip()]
        if len(lines) < 2:
            continue
        ts_line_idx = 1 if "-->" in lines[1] else (0 if "-->" in lines[0] else -1)
        if ts_line_idx == -1:
            continue
        start_s, end_s = lines[ts_line_idx].split("-->")
        text = " ".join(lines[ts_line_idx + 1 :])
        entries.append((_srt_ts_to_ms(start_s), _srt_ts_to_ms(end_s), text))
    return entries


def ingest_amateur_video(
    video_path: str | Path,
    transcript_path: str | Path | None = None,
    target_duration_s: int = 90,
    source_id: str = "Raw",
    use_whisper: bool = False,
) -> IngestManifest:
    """Ingest raw amateur footage + optional SRT transcript, trimming dead air into dramatic beats.

    When `transcript_path` is omitted and `video_path` points to a real local media file with `ffmpeg`
    on PATH, automatically runs FFmpeg visual scene-cut detection and `silencedetect` dead-air trimming.
    """
    uri = str(video_path)
    p = Path(video_path)
    has_srt = transcript_path is not None and Path(transcript_path).exists()
    if not has_srt and p.exists() and shutil.which("ffmpeg") is not None and shutil.which("ffprobe") is not None:
        from .media_ingest import ingest_media_auto

        return ingest_media_auto(
            p,
            target_duration_s=target_duration_s,
            source_id=source_id,
            use_whisper=use_whisper,
        )

    probed_ms = _probe_video_duration_ms(video_path)
    raw_entries: list[tuple[int, int, str]] = []

    if has_srt and transcript_path is not None:
        raw_entries = _parse_srt(Path(transcript_path).read_text(encoding="utf-8"))

    if not raw_entries:
        total_ms = probed_ms or (target_duration_s * 1000)
        seg = max(4_000, total_ms // 3)
        raw_entries = [
            (0, seg, "Opening raw handheld moment"),
            (seg, seg * 2, "Rising tension & camera motion"),
            (seg * 2, total_ms, "Peak dramatic payoff"),
        ]

    # Scene triage: compute dead-air trimmed between spoken/active spans & compress into tight timeline
    beats: list[SceneBeat] = []
    dead_air_ms = 0
    cursor_ms = 0
    prev_src_end = 0
    for idx, (src_start, src_end, text) in enumerate(raw_entries):
        if src_start > prev_src_end:
            dead_air_ms += src_start - prev_src_end
        prev_src_end = max(prev_src_end, src_end)

        dur_ms = max(3_000, src_end - src_start)
        emotion, tension = _score_emotion_tension(text)
        beats.append(
            SceneBeat(
                beat_id=f"beat_{idx:02d}",
                start_ms=cursor_ms,
                end_ms=cursor_ms + dur_ms,
                summary=text,
                emotion=emotion,
                tension=tension,
                source_start_ms=src_start,
                source_end_ms=src_end,
            )
        )
        cursor_ms += dur_ms

    # Pick highest-tension beat for climax and identify hook window
    peak_beat = max(beats, key=lambda b: b.tension)
    return IngestManifest(
        source_id=source_id,
        mode=IngestMode.AMATEUR_FOOTAGE,
        uri=uri,
        provenance="original_footage",
        target_duration_ms=max(cursor_ms, target_duration_s * 1000),
        entities=["Primary_Subject"],
        beats=beats,
        metadata={
            "probed_duration_ms": probed_ms,
            "dead_air_trimmed_ms": dead_air_ms,
            "hook_range": "0.0s..3.0s",
            "climax_beat_id": peak_beat.beat_id,
            "extract": ["transcript_with_emotion", "motion_beats", "audio_stems"],
        },
    )


def ingest_wayang_marathon(
    source_path: str | Path,
    transcript_path: str | Path,
    clip_duration_s: int = 90,
    override_file: str | Path | None = None,
    source_id: str = "Segment",
) -> IngestManifest:
    """Slice a timestamped wayang kulit performance into a tight cinema episode with optional HITL overrides."""
    overrides: dict[str, dict[str, Any]] = {}
    if override_file is not None and Path(override_file).exists():
        overrides = json.loads(Path(override_file).read_text(encoding="utf-8"))

    line_re = re.compile(
        r"^\[(?P<start>\d{2}:\d{2}:\d{2})\s*-\s*(?P<end>\d{2}:\d{2}:\d{2})\]\s*"
        r"PATHET:\s*(?P<pathet>[^|]+)\|\s*SPEAKER:\s*(?P<speaker>[^|]+)\|\s*"
        r"CUE:\s*(?P<cue>[^|]+)\|\s*(?P<text>.+)$"
    )

    beats: list[SceneBeat] = []
    entities: list[str] = []
    pathet = "Sanga"
    raw_start_ms: int | None = None
    raw_end_ms: int = 0
    cursor_ms = 0

    for idx, raw_line in enumerate(
        Path(transcript_path).read_text(encoding="utf-8").splitlines()
    ):
        line = raw_line.strip()
        if not line:
            continue
        m = line_re.match(line)
        if not m:
            continue
        s_ms = _hms_to_ms(m.group("start"))
        e_ms = _hms_to_ms(m.group("end"))
        if raw_start_ms is None:
            raw_start_ms = s_ms
        raw_end_ms = max(raw_end_ms, e_ms)
        pathet = m.group("pathet").strip()
        speaker = m.group("speaker").strip()
        cue = m.group("cue").strip()
        text = m.group("text").strip()
        beat_id = f"wayang_{idx:02d}"

        if beat_id in overrides:
            ov = overrides[beat_id]
            speaker = str(ov.get("speaker", speaker))
            cue = str(ov.get("cue", cue))

        if speaker not in entities and speaker.lower() != "dalang":
            entities.append(speaker)

        emotion, tension = _score_emotion_tension(text, cue)
        # Compress pacing tightly toward clip_duration_s while keeping all dialogue beats
        dur_ms = max(4_000, min(12_000, (e_ms - s_ms) // 3))
        beats.append(
            SceneBeat(
                beat_id=beat_id,
                start_ms=cursor_ms,
                end_ms=cursor_ms + dur_ms,
                summary=text,
                emotion=emotion,
                tension=tension,
                speaker=speaker,
                cue=cue,
                source_start_ms=s_ms,
                source_end_ms=e_ms,
            )
        )
        cursor_ms += dur_ms

    slice_start = raw_start_ms or 0
    slice_end = max(slice_start + 10_000, raw_end_ms)
    return IngestManifest(
        source_id=source_id,
        mode=IngestMode.WAYANG_MARATHON,
        uri=str(source_path),
        provenance="Wayang_Performance",
        target_duration_ms=max(cursor_ms, clip_duration_s * 1000),
        entities=entities or ["Bima", "Arjuna"],
        beats=beats,
        metadata={
            "pathet": pathet,
            "source_window_start_tc": ms_to_kino_timecode(slice_start),
            "source_window_end_tc": ms_to_kino_timecode(slice_end),
            "strip_cempurit": True,
            "strip_hand_shadows": True,
            "hitl_overrides_applied": len(overrides),
        },
    )


def ingest_editorial_article(
    article_md_path: str | Path,
    image_paths: list[str | Path],
    target_duration_s: int = 75,
    narration_lang: str = "en-US",
    source_id: str = "Brief",
) -> IngestManifest:
    """Ingest a news/editorial markdown article + supporting anchor images under Editorial_FactLock."""
    raw = Path(article_md_path).read_text(encoding="utf-8")
    headline = "Editorial Report"
    paragraphs: list[str] = []
    for block in re.split(r"\r?\n\r?\n", raw.strip()):
        cleaned = " ".join(ln.strip() for ln in block.splitlines() if ln.strip())
        if not cleaned:
            continue
        if cleaned.startswith("#"):
            headline = cleaned.lstrip("#").strip()
        else:
            paragraphs.append(cleaned)

    if not paragraphs:
        paragraphs = [headline]

    images = [str(p) for p in image_paths]
    total_ms = target_duration_s * 1000
    per_beat_ms = max(6_000, total_ms // len(paragraphs))
    beats: list[SceneBeat] = []
    cursor_ms = 0
    for idx, para in enumerate(paragraphs):
        emotion, tension = _score_emotion_tension(para)
        anchor = images[idx % len(images)] if images else None
        beats.append(
            SceneBeat(
                beat_id=f"editorial_{idx:02d}",
                start_ms=cursor_ms,
                end_ms=cursor_ms + per_beat_ms,
                summary=para,
                emotion=emotion,
                tension=tension,
                anchor_image=anchor,
            )
        )
        cursor_ms += per_beat_ms

    return IngestManifest(
        source_id=source_id,
        mode=IngestMode.EDITORIAL_FACT_LOCK,
        uri=str(article_md_path),
        provenance="editorial_reference",
        target_duration_ms=max(cursor_ms, total_ms),
        entities=[],
        beats=beats,
        metadata={
            "headline": headline,
            "images": images,
            "narration_lang": narration_lang,
            "keep_facts": True,
            "overlay_policy": "Strict_Factual_Label",
        },
    )


def ingest_literary_text(
    text_md_path: str | Path,
    provenance: str = "Public_Domain_Folklore",
    chapter_range: str = "act_1..act_2",
    target_duration_s: int = 110,
    source_id: str = "Book",
) -> IngestManifest:
    """Ingest folklore or novel chapters into narrative beats + character canon candidates."""
    raw = Path(text_md_path).read_text(encoding="utf-8")
    title = Path(text_md_path).stem
    paragraphs: list[str] = []
    acts: list[str] = []

    for block in re.split(r"\r?\n\r?\n", raw.strip()):
        cleaned = " ".join(ln.strip() for ln in block.splitlines() if ln.strip())
        if not cleaned:
            continue
        if cleaned.startswith("# "):
            title = cleaned[2:].strip()
        elif cleaned.startswith("##"):
            acts.append(cleaned.lstrip("#").strip())
        else:
            paragraphs.append(cleaned)

    # Heuristic proper-noun entity extraction (capitalized multi-word phrases, e.g. "Baru Klinting")
    entity_matches = re.findall(r"\b([A-Z][a-z]+(?:\s+[A-Z][a-z]+)+)\b", raw)
    entities: list[str] = []
    for match in entity_matches:
        ident = re.sub(r"[^A-Za-z0-9]+", "", match)
        if ident and ident not in entities and len(entities) < 6:
            entities.append(ident)

    if not paragraphs:
        paragraphs = [title]

    per_beat_ms = max(8_000, min(20_000, (target_duration_s * 1000) // len(paragraphs)))
    beats: list[SceneBeat] = []
    cursor_ms = 0
    for idx, para in enumerate(paragraphs):
        emotion, tension = _score_emotion_tension(para)
        beats.append(
            SceneBeat(
                beat_id=f"literary_{idx:02d}",
                start_ms=cursor_ms,
                end_ms=cursor_ms + per_beat_ms,
                summary=para,
                emotion=emotion,
                tension=tension,
            )
        )
        cursor_ms += per_beat_ms

    return IngestManifest(
        source_id=source_id,
        mode=IngestMode.FOLKLORE_REIMAGINE,
        uri=str(text_md_path),
        provenance=provenance,
        target_duration_ms=max(cursor_ms, target_duration_s * 1000),
        entities=entities or ["Protagonist"],
        beats=beats,
        metadata={
            "title": title,
            "acts": acts,
            "chapter_range": chapter_range,
            "voice_lang": "en-US",
            "captions_lang": "en-US",
        },
    )


def ingest_pattern_only(
    reference_beats: list[dict[str, Any]],
    original_title: str = "Original_Viral_Pacing",
    source_id: str = "PacingRef",
) -> IngestManifest:
    """Extract pacing rhythm & camera grammar ONLY, stripping all third-party identities & text."""
    beats: list[SceneBeat] = []
    cursor_ms = 0
    for idx, ref in enumerate(reference_beats):
        dur_ms = max(1_500, int(ref.get("duration_ms", 3_000)))
        tension = float(ref.get("tension", 0.7 if idx == 0 else 0.6))
        camera_grammar = str(ref.get("camera_grammar", "Dolly_In"))
        beats.append(
            SceneBeat(
                beat_id=f"pattern_{idx:02d}",
                start_ms=cursor_ms,
                end_ms=cursor_ms + dur_ms,
                summary=f"Original scene slot #{idx + 1} (identity stripped)",
                emotion="dynamic",
                tension=min(1.0, max(0.0, tension)),
                speaker=None,
                cue=camera_grammar,
            )
        )
        cursor_ms += dur_ms

    return IngestManifest(
        source_id=source_id,
        mode=IngestMode.PATTERN_ONLY,
        uri="pattern_only://abstract_pacing_arc",
        provenance="Pattern_Only_No_Identity",
        target_duration_ms=max(cursor_ms, 15_000),
        entities=["Original_Canon_Hero"],
        beats=beats,
        metadata={
            "title": original_title,
            "identity_stripped": True,
            "hook_ms": beats[0].end_ms if beats else 3_000,
        },
    )
