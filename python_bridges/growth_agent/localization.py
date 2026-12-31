"""Layer 6 — Cultural Glossary Localization, Safe-Zone Burn-In Captions (SRT/ASS), and Loudness Compliance."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any


DEFAULT_CULTURAL_GLOSSARY: dict[str, str] = {
    "Bharatayuddha": "Bharatayuddha (the Great War of the Bharatas)",
    "Gada Rujakpala": "Gada Rujakpala (Bima's sacred iron mace)",
    "Pathet Sanga": "Pathet Sanga (midnight gamelan dramatic mode)",
    "Kepyak": "Kepyak (metal percussion cues for battle rhythm)",
    "Cempurit": "Cempurit (shadow puppet horn support rods)",
    "Baru Klinting": "Baru Klinting (the cursed dragon-child of Java)",
    "Desa Pathok": "Desa Pathok (the mountain harvest village)",
    "Kurusetra": "Kurusetra (the sacred battlefield)",
    "Rawa Pening": "Rawa Pening (Lake of Clear Waters)",
}


def annotate_with_glossary(
    text: str,
    glossary: dict[str, str] | None = None,
) -> tuple[str, list[str]]:
    """Preserve cultural terms and return matched glossary entries for EN subtitle/dubbing context."""
    active = glossary or DEFAULT_CULTURAL_GLOSSARY
    matched: list[str] = []
    annotated = text
    for term, explanation in active.items():
        if term in annotated:
            matched.append(term)
            if explanation not in annotated:
                annotated = annotated.replace(term, explanation, 1)
    return annotated, matched


def _ms_to_srt_ts(ms: int) -> str:
    ms = max(0, ms)
    h = ms // 3_600_000
    m = (ms % 3_600_000) // 60_000
    s = (ms % 60_000) // 1000
    rem = ms % 1000
    return f"{h:02d}:{m:02d}:{s:02d},{rem:03d}"


def _ms_to_ass_ts(ms: int) -> str:
    ms = max(0, ms)
    h = ms // 3_600_000
    m = (ms % 3_600_000) // 60_000
    s = (ms % 60_000) // 1000
    cs = (ms % 1000) // 10
    return f"{h:d}:{m:02d}:{s:02d}.{cs:02d}"


def generate_srt_captions(beats: list[dict[str, Any]]) -> str:
    """Export standard SRT captions from scene beats."""
    blocks: list[str] = []
    for idx, b in enumerate(beats, start=1):
        start = _ms_to_srt_ts(int(b["start_ms"]))
        end = _ms_to_srt_ts(int(b["end_ms"]))
        text = str(b.get("summary", "")).strip()
        blocks.append(f"{idx}\n{start} --> {end}\n{text}\n")
    return "\n".join(blocks)


def generate_safe_zone_ass_captions(
    beats: list[dict[str, Any]],
    width: int = 1080,
    height: int = 1920,
    safe_zone: dict[str, float] | None = None,
    style_name: str = "Cinema_Serif_Clean",
) -> str:
    """Export ASS burn-in captions with explicit pixel margins respecting mobile 9:16 or cinema safe zones."""
    sz = safe_zone or {"x": 0.06, "y": 0.12, "width": 0.78, "height": 0.66}
    margin_l = int(round(sz["x"] * width))
    margin_r = int(round((1.0 - (sz["x"] + sz["width"])) * width))
    margin_v = int(round((1.0 - (sz["y"] + sz["height"])) * height))
    font_size = max(28, int(round(width * 0.044)))

    header = f"""[Script Info]
ScriptType: v4.00+
PlayResX: {width}
PlayResY: {height}
WrapStyle: 0

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
Style: {style_name},Georgia,{font_size},&H00FFFFFF,&H0000FFFF,&H00000000,&H64000000,0,0,0,0,100,100,0,0,1,2,1,2,{margin_l},{margin_r},{margin_v},1

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
"""
    lines = [header]
    for b in beats:
        start = _ms_to_ass_ts(int(b["start_ms"]))
        end = _ms_to_ass_ts(int(b["end_ms"]))
        text = str(b.get("summary", "")).replace("\n", "\\N").strip()
        lines.append(f"Dialogue: 0,{start},{end},{style_name},,0,0,0,,{text}")
    return "\n".join(lines) + "\n"


@dataclass
class AudioComplianceReport:
    passed: bool
    loudness_lufs: float
    true_peak_dbtp: float
    issues: list[str]


def check_audio_mastering_compliance(
    loudness_lufs: float,
    true_peak_dbtp: float = -1.0,
    target_lufs: float = -14.0,
    tolerance_lu: float = 1.0,
) -> AudioComplianceReport:
    """Validate audio master compliance against KINO's -14LUFS / -1.0dBTP broadcast/streaming standard."""
    issues: list[str] = []
    if abs(loudness_lufs - target_lufs) > tolerance_lu:
        issues.append(
            f"Integrated loudness {loudness_lufs}LUFS deviates from {target_lufs}LUFS (±{tolerance_lu}LU)."
        )
    if true_peak_dbtp > -1.0:
        issues.append(
            f"True peak {true_peak_dbtp}dBTP exceeds ceiling -1.0dBTP."
        )
    return AudioComplianceReport(
        passed=len(issues) == 0,
        loudness_lufs=loudness_lufs,
        true_peak_dbtp=true_peak_dbtp,
        issues=issues,
    )
