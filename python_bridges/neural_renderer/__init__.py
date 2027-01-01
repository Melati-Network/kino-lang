"""KINO Neural Renderer — RenderPlan consumer, Content-Addressed Store, OpenUSD Hybrid Backend, and Scale-to-Zero GPU Worker."""

from dataclasses import dataclass, asdict
import hashlib
import json
from pathlib import Path
from typing import Any


@dataclass
class WorkerArtifactManifest:
    episode_id: str
    plan_hash: str
    target_name: str
    target_hash: str
    artifact_path: str
    artifact_sha256: str
    language: str | None = None

    def save(self, path: str | Path) -> None:
        out = Path(path)
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(json.dumps(asdict(self), indent=2), encoding="utf-8")


def load_render_plan(plan_path: str | Path) -> dict[str, Any]:
    return json.loads(Path(plan_path).read_text(encoding="utf-8"))


def sha256_file(path: str | Path) -> str:
    h = hashlib.sha256()
    with Path(path).open("rb") as fh:
        for chunk in iter(lambda: fh.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def build_worker_manifest(
    plan: dict[str, Any],
    target_name: str,
    artifact_path: str | Path,
    language: str | None = None,
) -> WorkerArtifactManifest:
    """Create a lockstep-bound manifest matching the compiled RenderPlan hashes."""
    targets = {t["name"]: t for t in plan.get("targets", [])}
    if target_name not in targets:
        raise ValueError(f"Target '{target_name}' not found in RenderPlan targets: {list(targets)}")
    target = targets[target_name]
    artifact = Path(artifact_path)
    digest = sha256_file(artifact) if artifact.exists() else hashlib.sha256(str(artifact).encode()).hexdigest()
    return WorkerArtifactManifest(
        episode_id=plan["project_id"],
        plan_hash=plan["plan_hash"],
        target_name=target_name,
        target_hash=target["target_hash"],
        artifact_path=str(artifact),
        artifact_sha256=digest,
        language=language,
    )


from .artifact_store import ContentAddressedStore, StoredNodeArtifact  # noqa: E402
from .backends import (  # noqa: E402
    BlenderHeadlessBackend,
    CloudVideoApiBackend,
    FfmpegCinemaBackend,
    FfmpegFinisher,
    create_render_backend,
)
from .usd_hybrid import OpenUsdHybridBackend, emit_usda_camera_scene  # noqa: E402
from .worker import BuildResult, ScaleToZeroScheduler, WorkerState  # noqa: E402

__all__ = [
    "WorkerArtifactManifest",
    "load_render_plan",
    "sha256_file",
    "build_worker_manifest",
    "ContentAddressedStore",
    "StoredNodeArtifact",
    "OpenUsdHybridBackend",
    "emit_usda_camera_scene",
    "FfmpegFinisher",
    "FfmpegCinemaBackend",
    "BlenderHeadlessBackend",
    "CloudVideoApiBackend",
    "create_render_backend",
    "BuildResult",
    "ScaleToZeroScheduler",
    "WorkerState",
]
