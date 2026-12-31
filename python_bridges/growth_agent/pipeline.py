"""Layer 7 — Strict Lockstep Release Queue Publisher & Retention Telemetry Feedback Loop."""

from __future__ import annotations

from dataclasses import dataclass, asdict, field
import json
from pathlib import Path
import subprocess
from typing import Any


@dataclass
class ReleaseQueueItem:
    idempotency_key: str
    episode_id: str
    plan_hash: str
    target_name: str
    artifact_path: str
    title_en: str
    language: str = "en-US"
    platform: str = "youtube_official_api"
    tags: list[str] = field(default_factory=list)
    captions_ass_path: str | None = None
    captions_srt_path: str | None = None


@dataclass
class RetentionTelemetry:
    episode_id: str
    platform: str
    views: int
    hook_3s_hold_rate: float  # 0.0..1.0
    avg_view_percentage: float  # 0.0..1.0
    sharpest_dropoff_ms: int | None = None


@dataclass
class DirectorFeedback:
    episode_id: str
    tighten_hook_to_ms: int
    cut_pace_multiplier: float
    boost_climax_tension: bool
    recommendations: list[str] = field(default_factory=list)


def verify_and_enqueue_release(
    plan_path: str | Path,
    manifest_path: str | Path,
    ledger_path: str | Path,
    queue_path: str | Path,
    title_en: str,
    platform: str = "youtube_official_api",
    tags: list[str] | None = None,
    captions_ass_path: str | None = None,
    captions_srt_path: str | None = None,
    kino_bin: str = "kino",
) -> ReleaseQueueItem:
    """Verify artifact against RenderPlan via Rust `kino verify-publish` before enqueuing to `release_queue.json`."""
    proc = subprocess.run(
        [
            kino_bin,
            "verify-publish",
            "--plan",
            str(plan_path),
            "--manifest",
            str(manifest_path),
            "--ledger",
            str(ledger_path),
            "--format",
            "json",
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    report = json.loads(proc.stdout)
    if proc.returncode != 0 or report.get("status") != "OK":
        raise RuntimeError(
            f"Lockstep verify-publish rejected artifact: {json.dumps(report, indent=2)}"
        )

    manifest = json.loads(Path(manifest_path).read_text(encoding="utf-8"))
    idem_key = f"{manifest['episode_id']}::{manifest['plan_hash']}::{manifest['target_name']}"
    item = ReleaseQueueItem(
        idempotency_key=idem_key,
        episode_id=manifest["episode_id"],
        plan_hash=manifest["plan_hash"],
        target_name=manifest["target_name"],
        artifact_path=manifest["artifact_path"],
        title_en=title_en,
        language=manifest.get("language") or "en-US",
        platform=platform,
        tags=list(tags or []),
        captions_ass_path=captions_ass_path,
        captions_srt_path=captions_srt_path,
    )

    q_path = Path(queue_path)
    q_path.parent.mkdir(parents=True, exist_ok=True)
    existing: list[dict[str, Any]] = []
    if q_path.exists():
        existing = json.loads(q_path.read_text(encoding="utf-8"))

    # Idempotent upsert by idempotency_key
    existing = [e for e in existing if e.get("idempotency_key") != idem_key]
    existing.append(asdict(item))
    q_path.write_text(json.dumps(existing, indent=2, ensure_ascii=False), encoding="utf-8")
    return item


def write_release_queue(items: list[ReleaseQueueItem], path: str | Path) -> None:
    out = Path(path)
    out.parent.mkdir(parents=True, exist_ok=True)
    payload = [asdict(i) for i in items]
    out.write_text(json.dumps(payload, indent=2, ensure_ascii=False), encoding="utf-8")


def analyze_retention_telemetry(telemetry: RetentionTelemetry) -> DirectorFeedback:
    """Translate platform retention analytics into structured pacing/hook signals for the next episode's Director Agent."""
    recommendations: list[str] = []
    tighten_hook_to_ms = 3000
    cut_pace_multiplier = 1.0
    boost_climax_tension = False

    if telemetry.hook_3s_hold_rate < 0.65:
        tighten_hook_to_ms = 2200
        recommendations.append(
            f"3s hook hold rate is {telemetry.hook_3s_hold_rate:.0%} (<65%): open directly on peak motion beat and tighten hook_at to 0.0s..2.2s."
        )

    if telemetry.avg_view_percentage < 0.50:
        cut_pace_multiplier = 1.25
        boost_climax_tension = True
        recommendations.append(
            f"Average view percentage is {telemetry.avg_view_percentage:.0%} (<50%): increase shot cut density by 25% and insert mid-episode visual pattern interrupt."
        )

    if telemetry.sharpest_dropoff_ms is not None and telemetry.sharpest_dropoff_ms < 20_000:
        recommendations.append(
            f"Sharpest drop-off detected at {telemetry.sharpest_dropoff_ms / 1000.0:.1f}s: add camera angle switch (Dolly_In / OTS_Reply) and audio riser before {telemetry.sharpest_dropoff_ms / 1000.0:.1f}s."
        )

    if not recommendations:
        recommendations.append(
            "Retention curve is healthy: keep current hook timing, shot coverage rhythm, and lighting contrast."
        )

    return DirectorFeedback(
        episode_id=telemetry.episode_id,
        tighten_hook_to_ms=tighten_hook_to_ms,
        cut_pace_multiplier=cut_pace_multiplier,
        boost_climax_tension=boost_climax_tension,
        recommendations=recommendations,
    )
