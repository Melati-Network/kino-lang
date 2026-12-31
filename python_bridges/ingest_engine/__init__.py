"""KINO Ingest Engine — Universal Ingest contracts for Wayang, Amateur Footage, Editorial, and Literary inputs."""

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
    speaker: str | None = None
    anchor_image: str | None = None


@dataclass
class IngestManifest:
    source_id: str
    mode: IngestMode
    uri: str
    provenance: str
    beats: list[SceneBeat] = field(default_factory=list)
    metadata: dict[str, Any] = field(default_factory=dict)

    def to_json(self) -> str:
        return json.dumps(asdict(self), indent=2, ensure_ascii=False)

    def save(self, path: str | Path) -> None:
        out = Path(path)
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(self.to_json(), encoding="utf-8")
