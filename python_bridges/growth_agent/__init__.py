"""KINO Growth Agent — Cultural localization glossary and release queue contract."""

from dataclasses import dataclass, asdict, field
import json
from pathlib import Path


DEFAULT_CULTURAL_GLOSSARY: dict[str, str] = {
    "Bharatayuddha": "The Great War of the Bharatas (Bharatayuddha)",
    "Gada Rujakpala": "Rujakpala Mace (Bima's sacred iron club)",
    "Pathet Sanga": "Pathet Sanga (midnight gamelan dramatic mode)",
    "Kepyak": "Kepyak (metal percussion cues for battle rhythm)",
    "Cempurit": "Cempurit (shadow puppet horn support rods)",
}


@dataclass
class ReleaseQueueItem:
    episode_id: str
    plan_hash: str
    target_name: str
    artifact_path: str
    title_en: str
    language: str = "en-US"
    tags: list[str] = field(default_factory=list)


def write_release_queue(items: list[ReleaseQueueItem], path: str | Path) -> None:
    out = Path(path)
    out.parent.mkdir(parents=True, exist_ok=True)
    payload = [asdict(i) for i in items]
    out.write_text(json.dumps(payload, indent=2, ensure_ascii=False), encoding="utf-8")
