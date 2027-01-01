"""KINO Ingest Engine — Universal Ingest contracts and domain extractors."""

from dataclasses import dataclass, field, asdict
from enum import Enum
import json
from pathlib import Path
from typing import Any


class IngestMode(str, Enum):
    WAYANG_MARATHON = "Wayang_Marathon"
    AMATEUR_FOOTAGE = "Amateur_Footage"
    EDITORIAL_FACT_LOCK = "Editorial_FactLock"
    FOLKLORE_REIMAGINE = "Folklore_Reimagine"
    PATTERN_ONLY = "Pattern_Only_Pacing"


@dataclass
class SceneBeat:
    beat_id: str
    start_ms: int
    end_ms: int
    summary: str
    emotion: str = "neutral"
    tension: float = 0.5
    speaker: str | None = None
    cue: str | None = None
    anchor_image: str | None = None
    source_start_ms: int | None = None
    source_end_ms: int | None = None


@dataclass
class IngestManifest:
    source_id: str
    mode: IngestMode
    uri: str
    provenance: str
    target_duration_ms: int = 90_000
    entities: list[str] = field(default_factory=list)
    beats: list[SceneBeat] = field(default_factory=list)
    metadata: dict[str, Any] = field(default_factory=dict)

    def to_json(self) -> str:
        data = asdict(self)
        data["mode"] = self.mode.value
        return json.dumps(data, indent=2, ensure_ascii=False)

    def save(self, path: str | Path) -> None:
        out = Path(path)
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(self.to_json(), encoding="utf-8")


from .extractors import (  # noqa: E402
    ingest_amateur_video,
    ingest_editorial_article,
    ingest_literary_text,
    ingest_pattern_only,
    ingest_wayang_marathon,
    ms_to_kino_timecode,
)
from .media_ingest import (  # noqa: E402
    detect_silence_intervals,
    detect_visual_scenes,
    ingest_media_auto,
    probe_media,
    transcribe_with_whisper_cli,
)

__all__ = [
    "IngestMode",
    "SceneBeat",
    "IngestManifest",
    "ingest_amateur_video",
    "ingest_wayang_marathon",
    "ingest_editorial_article",
    "ingest_literary_text",
    "ingest_pattern_only",
    "ms_to_kino_timecode",
    "probe_media",
    "detect_visual_scenes",
    "detect_silence_intervals",
    "transcribe_with_whisper_cli",
    "ingest_media_auto",
]
